// Standalone C++ Reference Oracle for Audacity 3.7.9 libraries/lib-math.
// Compiled directly against unmodified upstream Audacity 3.7.9 C++ sources.

#include "mini_json.hpp"
#include "Internat.h"

#include "Biquad.h"
#include "Dither.h"
#include "EBUR128.h"
#include "Gain.h"
#include "InterpolateAudio.h"
#include "Matrix.h"
#include "PitchName.h"
#include "SampleFormat.h"

#include <cmath>
#include <cstdlib>
#include <iostream>
#include <string>
#include <vector>

static double read_float_val(const Json& j) {
    if (j.is_str()) {
        const auto& s = j.as_str();
        if (s == "NaN") return std::numeric_limits<double>::quiet_NaN();
        if (s == "Inf") return std::numeric_limits<double>::infinity();
        if (s == "-Inf") return -std::numeric_limits<double>::infinity();
    }
    return j.as_num();
}

static std::vector<float> read_f32_vec(const Json& arr) {
    std::vector<float> out;
    out.reserve(arr.as_arr().size());
    for (const auto& el : arr.as_arr()) {
        out.push_back(static_cast<float>(read_float_val(el)));
    }
    return out;
}

static Json f32_vec_to_json(const std::vector<float>& v) {
    Json::Array a;
    a.reserve(v.size());
    for (float x : v) a.emplace_back(static_cast<double>(x));
    return Json(std::move(a));
}

static Matrix read_matrix(const Json& rows_json) {
    const auto& rows = rows_json.as_arr();
    unsigned r = static_cast<unsigned>(rows.size());
    unsigned c = r > 0 ? static_cast<unsigned>(rows[0].as_arr().size()) : 0;
    Matrix m(r, c);
    for (unsigned i = 0; i < r; ++i) {
        const auto& row = rows[i].as_arr();
        for (unsigned j = 0; j < c; ++j) {
            m[i][j] = read_float_val(row[j]);
        }
    }
    return m;
}

static Json matrix_to_flat_json(const Matrix& m) {
    Json::Array a;
    a.reserve(m.Rows() * m.Cols());
    for (unsigned i = 0; i < m.Rows(); ++i)
        for (unsigned j = 0; j < m.Cols(); ++j)
            a.emplace_back(m[i][j]);
    return Json(std::move(a));
}

static Json handle_case(const Json& req) {
    const std::string op = req.at("op").as_str();
    const Json& args = req.at("args");

    if (op == "exp_gain") {
        double g = read_float_val(args.at("gain"));
        double res = ExpGain<double>(g);
        return Json(Json::Object{{"ok", true}, {"result", res}});
    }

    if (op == "freq_to_midi") {
        double f = read_float_val(args.at("freq"));
        return Json(Json::Object{{"ok", true}, {"result", FreqToMIDInote(f)}});
    }

    if (op == "midi_to_freq") {
        double m = read_float_val(args.at("midi"));
        return Json(Json::Object{{"ok", true}, {"result", MIDInoteToFreq(m)}});
    }

    if (op == "pitch_index") {
        double m = read_float_val(args.at("midi"));
        return Json(Json::Object{{"ok", true}, {"result", static_cast<int>(PitchIndex(m))}});
    }

    if (op == "pitch_octave") {
        double m = read_float_val(args.at("midi"));
        return Json(Json::Object{{"ok", true}, {"result", PitchOctave(m)}});
    }

    if (op == "pitch_name") {
        double m = read_float_val(args.at("midi"));
        std::string ch = args.at("choice").as_str();
        PitchNameChoice choice = PitchNameChoice::Sharps;
        if (ch == "flats") choice = PitchNameChoice::Flats;
        else if (ch == "both") choice = PitchNameChoice::Both;
        auto name = PitchName(m, choice).Translation();
        return Json(Json::Object{{"ok", true}, {"result", name}});
    }

    if (op == "pitch_name_absolute") {
        double m = read_float_val(args.at("midi"));
        std::string ch = args.at("choice").as_str();
        PitchNameChoice choice = PitchNameChoice::Sharps;
        if (ch == "flats") choice = PitchNameChoice::Flats;
        else if (ch == "both") choice = PitchNameChoice::Both;
        auto name = PitchName_Absolute(m, choice).Translation();
        return Json(Json::Object{{"ok", true}, {"result", name}});
    }

    if (op == "cheby_poly") {
        int order = args.at("order").as_int();
        double norm_freq = read_float_val(args.at("norm_freq"));
        return Json(Json::Object{{"ok", true}, {"result", Biquad::ChebyPoly(order, norm_freq)}});
    }

    if (op == "matrix_multiply") {
        Matrix a = read_matrix(args.at("a"));
        Matrix b = read_matrix(args.at("b"));
        Matrix c = MatrixMultiply(a, b);
        return Json(Json::Object{{"ok", true}, {"result", matrix_to_flat_json(c)}});
    }

    if (op == "matrix_invert") {
        Matrix a = read_matrix(args.at("a"));
        Matrix inv(a.Rows(), a.Cols());
        bool ok = InvertMatrix(a, inv);
        if (!ok) {
            return Json(Json::Object{{"ok", false}, {"error", "singular"}});
        }
        return Json(Json::Object{{"ok", true}, {"result", matrix_to_flat_json(inv)}});
    }

    if (op == "biquad_filter") {
        std::string kind = args.at("kind").as_str();
        int order = args.at("order").as_int();
        double fn = read_float_val(args.at("fn"));
        double fc = read_float_val(args.at("fc"));
        double ripple = args.has("ripple") ? read_float_val(args.at("ripple")) : 1.0;
        int subtype = args.at("subtype").as_str() == "highpass" ? Biquad::kHighPass : Biquad::kLowPass;
        std::vector<float> samples = read_f32_vec(args.at("samples"));

        ArrayOf<Biquad> sections;
        if (kind == "butterworth") {
            sections = Biquad::CalcButterworthFilter(order, fn, fc, subtype);
        } else if (kind == "cheby1") {
            sections = Biquad::CalcChebyshevType1Filter(order, fn, fc, ripple, subtype);
        } else if (kind == "cheby2") {
            sections = Biquad::CalcChebyshevType2Filter(order, fn, fc, ripple, subtype);
        } else {
            return Json(Json::Object{{"ok", false}, {"error", "unknown_filter_kind"}});
        }

        size_t num_sections = static_cast<size_t>((order + 1) / 2);
        std::vector<float> cur = samples;
        std::vector<float> next(samples.size(), 0.0f);
        for (size_t s = 0; s < num_sections; ++s) {
            sections[s].Reset();
            sections[s].Process(cur.data(), next.data(), static_cast<int>(cur.size()));
            cur.swap(next);
        }
        return Json(Json::Object{{"ok", true}, {"result", f32_vec_to_json(cur)}});
    }

    if (op == "ebur128") {
        double rate = read_float_val(args.at("rate"));
        const auto& ch_arr = args.at("channels").as_arr();
        size_t num_ch = ch_arr.size();
        std::vector<std::vector<float>> channels;
        channels.reserve(num_ch);
        size_t num_frames = 0;
        for (const auto& c : ch_arr) {
            channels.push_back(read_f32_vec(c));
            num_frames = channels.back().size();
        }
        EBUR128 meter(rate, num_ch);
        for (size_t i = 0; i < num_frames; ++i) {
            for (size_t ch = 0; ch < num_ch; ++ch) {
                meter.ProcessSampleFromChannel(channels[ch][i], ch);
            }
            meter.NextSample();
        }
        double loudness = meter.IntegrativeLoudness();
        return Json(Json::Object{{"ok", true}, {"result", loudness}});
    }

    if (op == "dither_f32_to_i16") {
        std::string mode = args.at("mode").as_str();
        std::vector<float> src = read_f32_vec(args.at("samples"));
        DitherType dt = DitherType::none;
        if (mode == "rectangle") dt = DitherType::rectangle;
        else if (mode == "triangle") dt = DitherType::triangle;
        else if (mode == "shaped") dt = DitherType::shaped;

        std::srand(12345);
        Dither dither;
        std::vector<short> dst(src.size(), 0);
        if (!src.empty()) {
            dither.Apply(
                dt,
                reinterpret_cast<constSamplePtr>(src.data()), floatSample,
                reinterpret_cast<samplePtr>(dst.data()), int16Sample,
                static_cast<unsigned int>(src.size()),
                1, 1
            );
        }
        Json::Array out;
        out.reserve(dst.size());
        for (short s : dst) out.emplace_back(static_cast<int>(s));
        return Json(Json::Object{{"ok", true}, {"result", Json(std::move(out))}});
    }

    if (op == "dither_i16_to_f32") {
        const auto& arr = args.at("samples").as_arr();
        std::vector<short> src;
        src.reserve(arr.size());
        for (const auto& el : arr) src.push_back(static_cast<short>(el.as_int()));
        Dither dither;
        std::vector<float> dst(src.size(), 0.0f);
        if (!src.empty()) {
            dither.Apply(
                DitherType::none,
                reinterpret_cast<constSamplePtr>(src.data()), int16Sample,
                reinterpret_cast<samplePtr>(dst.data()), floatSample,
                static_cast<unsigned int>(src.size()),
                1, 1
            );
        }
        return Json(Json::Object{{"ok", true}, {"result", f32_vec_to_json(dst)}});
    }

    if (op == "dither_i16_to_i24") {
        const auto& arr = args.at("samples").as_arr();
        std::vector<short> src;
        src.reserve(arr.size());
        for (const auto& el : arr) src.push_back(static_cast<short>(el.as_int()));
        Dither dither;
        std::vector<int> dst(src.size(), 0);
        if (!src.empty()) {
            dither.Apply(
                DitherType::none,
                reinterpret_cast<constSamplePtr>(src.data()), int16Sample,
                reinterpret_cast<samplePtr>(dst.data()), int24Sample,
                static_cast<unsigned int>(src.size()),
                1, 1
            );
        }
        Json::Array out;
        out.reserve(dst.size());
        for (int s : dst) out.emplace_back(s);
        return Json(Json::Object{{"ok", true}, {"result", Json(std::move(out))}});
    }

    if (op == "interpolate_audio") {
        std::vector<float> buf = read_f32_vec(args.at("samples"));
        size_t first_bad = static_cast<size_t>(args.at("first_bad").as_int());
        size_t num_bad = static_cast<size_t>(args.at("num_bad").as_int());
        std::srand(42);
        InterpolateAudio(buf.data(), buf.size(), first_bad, num_bad);
        return Json(Json::Object{{"ok", true}, {"result", f32_vec_to_json(buf)}});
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
