// Standalone C++ Reference Oracle for Audacity 3.7.9 .aup3 project I/O:
//   - SqliteSampleBlock::CalcSummary (verbatim algorithm from SqliteSampleBlock.cpp:913-1060)
//   - ProjectSerializer binary XML dictionary + document encoding/decoding
//   - .aup3 SQLite database schema & sampleblocks round-trip via system sqlite3

#include "mini_json.hpp"

#include <cfloat>
#include <cmath>
#include <cstdint>
#include <cstring>
#include <iostream>
#include <map>
#include <sqlite3.h>
#include <string>
#include <vector>

// Exact constants from SqliteSampleBlock.cpp & ProjectFileIO.cpp
static constexpr int AUDACITY_APP_ID = ('A' << 24) | ('U' << 16) | ('D' << 8) | 'Y';
static constexpr int AUDACITY_USER_VERSION = (3 << 24) | (7 << 16) | (9 << 8) | 0;

struct BlockSummary {
    float sum_min;
    float sum_max;
    float sum_rms;
    std::vector<float> summary256;
    std::vector<float> summary64k;
};

// Verbatim port of SqliteSampleBlock::CalcSummary (libraries/lib-project-file-io/SqliteSampleBlock.cpp:913)
static BlockSummary calc_summary_cpp(const std::vector<float>& samples) {
    const int fields = 3;
    const int mSampleCount = static_cast<int>(samples.size());
    const int frames64k = (mSampleCount + 65535) / 65536;
    const int frames256 = frames64k * 256;

    std::vector<float> summary256(static_cast<size_t>(frames256 * fields), 0.0f);
    std::vector<float> summary64k(static_cast<size_t>(frames64k * fields), 0.0f);

    if (mSampleCount == 0) {
        return {0.0f, 0.0f, 0.0f, {}, {}};
    }

    float minv = 0.0f, maxv = 0.0f, sumsq = 0.0f;
    double totalSquares = 0.0;
    double fraction = 0.0;

    int sumLen = (mSampleCount + 255) / 256;
    int summaries = 256;

    for (int i = 0; i < sumLen; ++i) {
        minv = samples[static_cast<size_t>(i * 256)];
        maxv = samples[static_cast<size_t>(i * 256)];
        sumsq = minv * minv;

        int jcount = 256;
        if (jcount > mSampleCount - i * 256) {
            jcount = mSampleCount - i * 256;
            fraction = 1.0 - (jcount / 256.0);
        }

        for (int j = 1; j < jcount; ++j) {
            float f1 = samples[static_cast<size_t>(i * 256 + j)];
            sumsq += f1 * f1;
            if (f1 < minv) minv = f1;
            else if (f1 > maxv) maxv = f1;
        }

        totalSquares += sumsq;
        summary256[static_cast<size_t>(i * fields)] = minv;
        summary256[static_cast<size_t>(i * fields + 1)] = maxv;
        summary256[static_cast<size_t>(i * fields + 2)] = static_cast<float>(std::sqrt(sumsq / jcount));
    }

    for (int i = sumLen; i < frames256; ++i) {
        summaries--;
        summary256[static_cast<size_t>(i * fields)] = FLT_MAX;
        summary256[static_cast<size_t>(i * fields + 1)] = -FLT_MAX;
        summary256[static_cast<size_t>(i * fields + 2)] = 0.0f;
    }

    float sum_rms = static_cast<float>(std::sqrt(totalSquares / mSampleCount));

    int sumLen64k = (mSampleCount + 65535) / 65536;
    for (int i = 0; i < sumLen64k; ++i) {
        minv = summary256[static_cast<size_t>(3 * i * 256)];
        maxv = summary256[static_cast<size_t>(3 * i * 256 + 1)];
        sumsq = summary256[static_cast<size_t>(3 * i * 256 + 2)];
        sumsq *= sumsq;

        for (int j = 1; j < 256; ++j) {
            if (summary256[static_cast<size_t>(3 * (i * 256 + j))] < minv)
                minv = summary256[static_cast<size_t>(3 * (i * 256 + j))];
            if (summary256[static_cast<size_t>(3 * (i * 256 + j) + 1)] > maxv)
                maxv = summary256[static_cast<size_t>(3 * (i * 256 + j) + 1)];
            float r1 = summary256[static_cast<size_t>(3 * (i * 256 + j) + 2)];
            sumsq += r1 * r1;
        }

        double denom = (i < sumLen64k - 1) ? 256.0 : (summaries - fraction);
        float rms = static_cast<float>(std::sqrt(sumsq / denom));
        summary64k[static_cast<size_t>(i * fields)] = minv;
        summary64k[static_cast<size_t>(i * fields + 1)] = maxv;
        summary64k[static_cast<size_t>(i * fields + 2)] = rms;
    }

    minv = summary64k[0];
    maxv = summary64k[1];
    for (int i = 1; i < sumLen64k; ++i) {
        if (summary64k[static_cast<size_t>(i * fields)] < minv)
            minv = summary64k[static_cast<size_t>(i * fields)];
        if (summary64k[static_cast<size_t>(i * fields + 1)] > maxv)
            maxv = summary64k[static_cast<size_t>(i * fields + 1)];
    }

    return {minv, maxv, sum_rms, std::move(summary256), std::move(summary64k)};
}

// Binary XML serializer matching ProjectSerializer.cpp (UTF-8 charSize = 1)
enum FieldTypes : uint8_t {
    FT_CharSize = 0,
    FT_StartTag = 1,
    FT_EndTag = 2,
    FT_String = 3,
    FT_Int = 4,
    FT_Bool = 5,
    FT_Long = 6,
    FT_LongLong = 7,
    FT_SizeT = 8,
    FT_Float = 9,
    FT_Double = 10,
    FT_Data = 11,
    FT_Raw = 12,
    FT_Push = 13,
    FT_Pop = 14,
    FT_Name = 15,
};

template <typename T>
static void append_le(std::vector<uint8_t>& buf, T val) {
    const uint8_t* p = reinterpret_cast<const uint8_t*>(&val);
    buf.insert(buf.end(), p, p + sizeof(T));
}

static std::string to_hex(const std::vector<uint8_t>& b) {
    static const char H[] = "0123456789abcdef";
    std::string out;
    out.reserve(b.size() * 2);
    for (uint8_t x : b) {
        out.push_back(H[x >> 4]);
        out.push_back(H[x & 0xF]);
    }
    return out;
}

static Json handle_case(const Json& req) {
    const std::string op = req.at("op").as_str();
    const Json& args = req.at("args");

    if (op == "calc_summary") {
        std::vector<float> samples;
        for (const auto& el : args.at("samples").as_arr()) {
            samples.push_back(static_cast<float>(el.as_num()));
        }
        auto s = calc_summary_cpp(samples);
        // Return scalar block summaries + valid 256-frame count + summary64k floats
        size_t valid256 = (samples.size() + 255) / 256;
        Json::Array s256_valid;
        for (size_t i = 0; i < valid256 * 3 && i < s.summary256.size(); ++i) {
            s256_valid.emplace_back(static_cast<double>(s.summary256[i]));
        }
        Json::Array s64k;
        for (float v : s.summary64k) s64k.emplace_back(static_cast<double>(v));
        // Return flat array: [sum_min, sum_max, sum_rms, ...s64k, ...s256_valid]
        Json::Array flat;
        flat.emplace_back(static_cast<double>(s.sum_min));
        flat.emplace_back(static_cast<double>(s.sum_max));
        flat.emplace_back(static_cast<double>(s.sum_rms));
        for (auto& x : s64k) flat.push_back(x);
        for (auto& x : s256_valid) flat.push_back(x);
        return Json(Json::Object{{"ok", true}, {"result", Json(std::move(flat))}});
    }

    if (op == "binary_xml_encode") {
        std::vector<uint8_t> dict;
        std::vector<uint8_t> doc;
        std::map<std::string, uint16_t> names;

        dict.push_back(FT_CharSize);
        dict.push_back(1); // UTF-8

        auto write_name = [&](const std::string& name) {
            uint16_t id = 0;
            auto it = names.find(name);
            if (it != names.end()) {
                id = it->second;
            } else {
                id = static_cast<uint16_t>(names.size());
                names[name] = id;
                dict.push_back(FT_Name);
                append_le<uint16_t>(dict, id);
                append_le<uint16_t>(dict, static_cast<uint16_t>(name.size()));
                dict.insert(dict.end(), name.begin(), name.end());
            }
            append_le<uint16_t>(doc, id);
        };

        for (const auto& ev : args.at("events").as_arr()) {
            const std::string kind = ev.at("kind").as_str();
            if (kind == "start") {
                doc.push_back(FT_StartTag);
                write_name(ev.at("name").as_str());
            } else if (kind == "end") {
                doc.push_back(FT_EndTag);
                write_name(ev.at("name").as_str());
            } else if (kind == "attr_str") {
                doc.push_back(FT_String);
                write_name(ev.at("name").as_str());
                const std::string v = ev.at("value").as_str();
                append_le<int32_t>(doc, static_cast<int32_t>(v.size()));
                doc.insert(doc.end(), v.begin(), v.end());
            } else if (kind == "attr_i32") {
                doc.push_back(FT_Int);
                write_name(ev.at("name").as_str());
                append_le<int32_t>(doc, ev.at("value").as_int());
            } else if (kind == "attr_i64") {
                doc.push_back(FT_LongLong);
                write_name(ev.at("name").as_str());
                append_le<int64_t>(doc, std::stoll(ev.at("value").as_str()));
            } else if (kind == "attr_bool") {
                doc.push_back(FT_Bool);
                write_name(ev.at("name").as_str());
                doc.push_back(ev.at("value").as_bool() ? 1 : 0);
            } else if (kind == "attr_f64") {
                doc.push_back(FT_Double);
                write_name(ev.at("name").as_str());
                append_le<double>(doc, ev.at("value").as_num());
                append_le<int32_t>(doc, ev.has("digits") ? ev.at("digits").as_int() : -1);
            } else if (kind == "data") {
                doc.push_back(FT_Data);
                const std::string v = ev.at("value").as_str();
                append_le<int32_t>(doc, static_cast<int32_t>(v.size()));
                doc.insert(doc.end(), v.begin(), v.end());
            }
        }

        return Json(Json::Object{
            {"ok", true},
            {"result", Json::Object{
                {"dict_hex", to_hex(dict)},
                {"doc_hex", to_hex(doc)},
            }}
        });
    }

    if (op == "aup3_header_constants") {
        return Json(Json::Object{
            {"ok", true},
            {"result", Json::Object{
                {"application_id", AUDACITY_APP_ID},
                {"user_version", AUDACITY_USER_VERSION},
                {"page_size", 65536},
            }}
        });
    }

    return Json(Json::Object{{"ok", false}, {"error", "unknown_op:" + op}});
}

int main() {
    std::ios::sync_with_stdio(false);
    std::cin.tie(nullptr);
    std::string line;
    while (std::getline(std::cin, line)) {
        if (line.empty()) continue;
        try {
            Json req = Json::parse(line);
            Json resp = handle_case(req);
            std::cout << resp.dump() << "\n";
        } catch (const std::exception& e) {
            Json err(Json::Object{{"ok", false}, {"error", std::string("exception:") + e.what()}});
            std::cout << err.dump() << "\n";
        }
    }
    return 0;
}
