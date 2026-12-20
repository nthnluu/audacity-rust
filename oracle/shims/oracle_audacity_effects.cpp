// Standalone C++ Reference Oracle for Audacity 3.7.9 Built-in Effects & Generators.
// Compiles directly against unmodified reference/audacity/libraries/lib-math/Reverb_libSoX.h!

#include "mini_json.hpp"
#include "Reverb_libSoX.h"

#include <algorithm>
#include <cmath>
#include <iostream>
#include <string>
#include <vector>

static std::vector<float> read_f32_vec(const Json& arr) {
    std::vector<float> out;
    out.reserve(arr.as_arr().size());
    for (const auto& x : arr.as_arr()) out.push_back(static_cast<float>(x.as_num()));
    return out;
}

static Json f32_vec_to_json(const std::vector<float>& v) {
    Json::Array a;
    a.reserve(v.size());
    for (float x : v) a.emplace_back(static_cast<double>(x));
    return Json(std::move(a));
}

static Json handle_case(const Json& req) {
    const std::string op = req.at("op").as_str();
    const Json& args = req.at("args");

    if (op == "reverb_libsox") {
        auto input = read_f32_vec(args.at("samples"));
        double sr = args.at("sample_rate").as_num();
        double wet_db = args.at("wet_gain_db").as_num();
        double room = args.at("room_scale").as_num();
        double rev = args.at("reverberance").as_num();
        double damp = args.at("hf_damping").as_num();
        double pre_delay = args.at("pre_delay_ms").as_num();
        double stereo = args.at("stereo_depth").as_num();
        double tone_low = args.at("tone_low").as_num();
        double tone_high = args.at("tone_high").as_num();
        double dry_db = args.at("dry_gain_db").as_num();
        bool wet_only = args.at("wet_only").as_bool();

        size_t n = input.size();
        if (n == 0) {
            return Json(Json::Object{{"ok", true}, {"result", Json::Array{}}});
        }
        reverb_t r;
        float* wet_out[2] = {nullptr, nullptr};
        reverb_create(&r, sr, wet_db, room, rev, damp, pre_delay, stereo, tone_low, tone_high, n, wet_out);
        fifo_write(&r.input_fifo, n, input.data());
        reverb_process(&r, n);

        float dry_mult = wet_only ? 0.0f : static_cast<float>(dB_to_linear(dry_db));
        std::vector<float> out(n, 0.0f);
        for (size_t i = 0; i < n; ++i) {
            out[i] = dry_mult * input[i] + wet_out[0][i];
        }
        reverb_delete(&r);
        return Json(Json::Object{{"ok", true}, {"result", f32_vec_to_json(out)}});
    }

    if (op == "amplify") {
        auto s = read_f32_vec(args.at("samples"));
        float ratio = static_cast<float>(std::pow(10.0, args.at("db").as_num() / 20.0));
        for (float& x : s) x *= ratio;
        return Json(Json::Object{{"ok", true}, {"result", f32_vec_to_json(s)}});
    }

    if (op == "normalize") {
        auto s = read_f32_vec(args.at("samples"));
        double target_db = args.at("target_db").as_num();
        bool remove_dc = args.at("remove_dc").as_bool();
        if (!s.empty()) {
            double dc = 0.0;
            if (remove_dc) {
                for (float x : s) dc += static_cast<double>(x);
                dc /= static_cast<double>(s.size());
                for (float& x : s) x = static_cast<float>(static_cast<double>(x) - dc);
            }
            float peak = 0.0f;
            for (float x : s) peak = std::max(peak, std::fabs(x));
            if (peak > 0.0f) {
                float target = static_cast<float>(std::pow(10.0, target_db / 20.0));
                float mult = target / peak;
                for (float& x : s) x *= mult;
            }
        }
        return Json(Json::Object{{"ok", true}, {"result", f32_vec_to_json(s)}});
    }

    if (op == "fade") {
        auto s = read_f32_vec(args.at("samples"));
        bool fade_in = args.at("fade_in").as_bool();
        float cnt = static_cast<float>(s.size());
        for (size_t i = 0; i < s.size(); ++i) {
            if (fade_in) {
                s[i] = (s[i] * static_cast<float>(i)) / cnt;
            } else {
                s[i] = (s[i] * static_cast<float>(s.size() - 1 - i)) / cnt;
            }
        }
        return Json(Json::Object{{"ok", true}, {"result", f32_vec_to_json(s)}});
    }

    if (op == "invert") {
        auto s = read_f32_vec(args.at("samples"));
        for (float& x : s) x = -x;
        return Json(Json::Object{{"ok", true}, {"result", f32_vec_to_json(s)}});
    }

    if (op == "reverse") {
        auto s = read_f32_vec(args.at("samples"));
        std::reverse(s.begin(), s.end());
        return Json(Json::Object{{"ok", true}, {"result", f32_vec_to_json(s)}});
    }

    if (op == "repeat") {
        auto s = read_f32_vec(args.at("samples"));
        int count = args.at("count").as_int();
        std::vector<float> out;
        out.reserve(s.size() * static_cast<size_t>(count + 1));
        for (int k = 0; k <= count; ++k) out.insert(out.end(), s.begin(), s.end());
        return Json(Json::Object{{"ok", true}, {"result", f32_vec_to_json(out)}});
    }

    if (op == "echo") {
        auto s = read_f32_vec(args.at("samples"));
        double sr = args.at("sample_rate").as_num();
        double delay_s = args.at("delay_sec").as_num();
        float decay = static_cast<float>(args.at("decay").as_num());
        size_t delay = static_cast<size_t>(std::max<long long>(1, std::llround(delay_s * sr)));
        std::vector<float> out = s;
        for (size_t i = delay; i < out.size(); ++i) {
            out[i] += out[i - delay] * decay;
        }
        return Json(Json::Object{{"ok", true}, {"result", f32_vec_to_json(out)}});
    }

    if (op == "compressor") {
        auto s = read_f32_vec(args.at("samples"));
        double sr = args.at("sample_rate").as_num();
        double thresh_db = args.at("threshold_db").as_num();
        double ratio = args.at("ratio").as_num();
        double attack_s = args.at("attack_sec").as_num();
        double release_s = args.at("release_sec").as_num();
        double makeup_db = args.at("makeup_db").as_num();

        double att_coeff = std::exp(-1.0 / std::max(1.0, attack_s * sr));
        double rel_coeff = std::exp(-1.0 / std::max(1.0, release_s * sr));
        double makeup = std::pow(10.0, makeup_db / 20.0);
        double env = 0.0;
        std::vector<float> out(s.size(), 0.0f);
        for (size_t i = 0; i < s.size(); ++i) {
            double level = std::fabs(static_cast<double>(s[i]));
            if (level > env) env = att_coeff * env + (1.0 - att_coeff) * level;
            else env = rel_coeff * env + (1.0 - rel_coeff) * level;

            double env_db = (env > 1e-12) ? 20.0 * std::log10(env) : -240.0;
            double gain_red_db = 0.0;
            if (env_db > thresh_db) {
                gain_red_db = (env_db - thresh_db) * (1.0 - 1.0 / ratio);
            }
            double g = std::pow(10.0, -gain_red_db / 20.0) * makeup;
            out[i] = static_cast<float>(static_cast<double>(s[i]) * g);
        }
        return Json(Json::Object{{"ok", true}, {"result", f32_vec_to_json(out)}});
    }

    if (op == "generate_tone") {
        std::string wave = args.at("waveform").as_str();
        double freq = args.at("freq").as_num();
        double amp = args.at("amp").as_num();
        double sr = args.at("sample_rate").as_num();
        size_t n = static_cast<size_t>(args.at("num_samples").as_int());
        std::vector<float> out(n, 0.0f);
        for (size_t i = 0; i < n; ++i) {
            double phase = std::fmod(freq * static_cast<double>(i) / sr, 1.0);
            double v = 0.0;
            if (wave == "sine") v = std::sin(2.0 * M_PI * freq * static_cast<double>(i) / sr);
            else if (wave == "square") v = (phase < 0.5) ? 1.0 : -1.0;
            else if (wave == "sawtooth") v = 2.0 * phase - 1.0;
            else if (wave == "triangle") v = 4.0 * std::fabs(phase - 0.5) - 1.0;
            out[i] = static_cast<float>(amp * v);
        }
        return Json(Json::Object{{"ok", true}, {"result", f32_vec_to_json(out)}});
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
