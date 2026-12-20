// Standalone C++ Reference Oracle for Audacity 3.7.9 Audio I/O:
//   - Canonical RIFF/WAVE PCM (16-bit, 24-bit, 32-bit IEEE float) encoding & decoding
//   - Peak & RMS VU meter dB computation matching Audacity MeterPanel

#include "mini_json.hpp"

#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstring>
#include <iostream>
#include <string>
#include <vector>

static void push_u16(std::vector<uint8_t>& b, uint16_t v) {
    b.push_back(static_cast<uint8_t>(v & 0xFF));
    b.push_back(static_cast<uint8_t>((v >> 8) & 0xFF));
}
static void push_u32(std::vector<uint8_t>& b, uint32_t v) {
    b.push_back(static_cast<uint8_t>(v & 0xFF));
    b.push_back(static_cast<uint8_t>((v >> 8) & 0xFF));
    b.push_back(static_cast<uint8_t>((v >> 16) & 0xFF));
    b.push_back(static_cast<uint8_t>((v >> 24) & 0xFF));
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

static std::vector<uint8_t> encode_wav_cpp(
    const std::vector<std::vector<float>>& channels,
    uint32_t sample_rate,
    const std::string& format
) {
    uint16_t num_ch = static_cast<uint16_t>(channels.size());
    size_t num_frames = channels.empty() ? 0 : channels[0].size();
    uint16_t audio_fmt = (format == "f32") ? 3 : 1;
    uint16_t bits = (format == "i16") ? 16 : (format == "i24" ? 24 : 32);
    uint16_t block_align = static_cast<uint16_t>(num_ch * (bits / 8));
    uint32_t byte_rate = sample_rate * block_align;
    uint32_t data_bytes = static_cast<uint32_t>(num_frames * block_align);

    std::vector<uint8_t> out;
    out.reserve(44 + data_bytes);
    out.insert(out.end(), {'R', 'I', 'F', 'F'});
    push_u32(out, 36 + data_bytes);
    out.insert(out.end(), {'W', 'A', 'V', 'E'});
    out.insert(out.end(), {'f', 'm', 't', ' '});
    push_u32(out, 16);
    push_u16(out, audio_fmt);
    push_u16(out, num_ch);
    push_u32(out, sample_rate);
    push_u32(out, byte_rate);
    push_u16(out, block_align);
    push_u16(out, bits);
    out.insert(out.end(), {'d', 'a', 't', 'a'});
    push_u32(out, data_bytes);

    for (size_t i = 0; i < num_frames; ++i) {
        for (size_t ch = 0; ch < num_ch; ++ch) {
            float s = channels[ch][i];
            if (format == "f32") {
                uint8_t raw[4];
                std::memcpy(raw, &s, 4);
                out.insert(out.end(), raw, raw + 4);
            } else if (format == "i16") {
                float cl = std::max(-1.0f, std::min(1.0f, s));
                long v = std::lrintf(cl * 32768.0f);
                v = std::max<long>(-32768, std::min<long>(32767, v));
                push_u16(out, static_cast<uint16_t>(static_cast<int16_t>(v)));
            } else if (format == "i24") {
                float cl = std::max(-1.0f, std::min(1.0f, s));
                long v = std::lrintf(cl * 8388608.0f);
                v = std::max<long>(-8388608, std::min<long>(8388607, v));
                int32_t iv = static_cast<int32_t>(v);
                out.push_back(static_cast<uint8_t>(iv & 0xFF));
                out.push_back(static_cast<uint8_t>((iv >> 8) & 0xFF));
                out.push_back(static_cast<uint8_t>((iv >> 16) & 0xFF));
            }
        }
    }
    return out;
}

static Json handle_case(const Json& req) {
    const std::string op = req.at("op").as_str();
    const Json& args = req.at("args");

    if (op == "wav_encode_hex") {
        std::vector<std::vector<float>> chs;
        for (const auto& c : args.at("channels").as_arr()) {
            std::vector<float> v;
            for (const auto& x : c.as_arr()) v.push_back(static_cast<float>(x.as_num()));
            chs.push_back(std::move(v));
        }
        auto bytes = encode_wav_cpp(chs, static_cast<uint32_t>(args.at("sample_rate").as_int()), args.at("format").as_str());
        return Json(Json::Object{{"ok", true}, {"result", to_hex(bytes)}});
    }

    if (op == "meter_peak_rms") {
        std::vector<float> samples;
        for (const auto& x : args.at("samples").as_arr())
            samples.push_back(static_cast<float>(x.as_num()));
        float peak = 0.0f;
        double sumsq = 0.0;
        for (float s : samples) {
            float a = std::fabs(s);
            if (a > peak) peak = a;
            sumsq += static_cast<double>(s) * static_cast<double>(s);
        }
        float rms = samples.empty() ? 0.0f : static_cast<float>(std::sqrt(sumsq / samples.size()));
        double peak_db = (peak > 1e-10f) ? 20.0 * std::log10(static_cast<double>(peak)) : -200.0;
        double rms_db = (rms > 1e-10f) ? 20.0 * std::log10(static_cast<double>(rms)) : -200.0;
        return Json(Json::Object{
            {"ok", true},
            {"result", Json::Array{static_cast<double>(peak), static_cast<double>(rms), peak_db, rms_db}}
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
