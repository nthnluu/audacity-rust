// Standalone C++ Reference Oracle for Audacity 3.7.9 Mixer (pan law, mute/solo,
// multi-track stereo/mono downmix, and sample-rate conversion).

#include "mini_json.hpp"

#include <algorithm>
#include <cmath>
#include <iostream>
#include <string>
#include <utility>
#include <vector>

// Exact linear pan law from libraries/lib-wave-track/WaveTrack.cpp:895-899
static std::pair<float, float> audacity_pan_gains(float gain, float pan) {
    float left = 1.0f;
    float right = 1.0f;
    if (pan < 0.0f) right = pan + 1.0f;
    else if (pan > 0.0f) left = 1.0f - pan;
    return {left * gain, right * gain};
}

static std::vector<float> resample_linear_cpp(const std::vector<float>& src, double src_rate, double dst_rate) {
    if (src.empty() || src_rate <= 0.0 || dst_rate <= 0.0) return {};
    if (src_rate == dst_rate) return src;
    double ratio = dst_rate / src_rate;
    size_t out_len = static_cast<size_t>(std::llround(src.size() * ratio));
    std::vector<float> out(out_len, 0.0f);
    for (size_t i = 0; i < out_len; ++i) {
        double pos = static_cast<double>(i) / ratio;
        size_t i0 = static_cast<size_t>(std::floor(pos));
        double frac = pos - static_cast<double>(i0);
        if (i0 >= src.size() - 1) {
            out[i] = src.back();
        } else {
            out[i] = static_cast<float>(src[i0] * (1.0 - frac) + src[i0 + 1] * frac);
        }
    }
    return out;
}

static Json handle_case(const Json& req) {
    const std::string op = req.at("op").as_str();
    const Json& args = req.at("args");

    if (op == "pan_gains") {
        float g = static_cast<float>(args.at("gain").as_num());
        float p = static_cast<float>(args.at("pan").as_num());
        auto [l, r] = audacity_pan_gains(g, p);
        return Json(Json::Object{{"ok", true}, {"result", Json::Array{static_cast<double>(l), static_cast<double>(r)}}});
    }

    if (op == "resample_linear") {
        std::vector<float> src;
        for (const auto& x : args.at("samples").as_arr())
            src.push_back(static_cast<float>(x.as_num()));
        auto out = resample_linear_cpp(src, args.at("src_rate").as_num(), args.at("dst_rate").as_num());
        Json::Array arr;
        arr.reserve(out.size());
        for (float x : out) arr.emplace_back(static_cast<double>(x));
        return Json(Json::Object{{"ok", true}, {"result", Json(std::move(arr))}});
    }

    if (op == "mix_stereo") {
        double out_rate = args.at("out_rate").as_num();
        const auto& tracks = args.at("tracks").as_arr();

        bool any_solo = false;
        for (const auto& t : tracks) {
            if (t.at("solo").as_bool()) { any_solo = true; break; }
        }

        struct PreparedTrack {
            std::vector<float> left;
            std::vector<float> right;
            float lg;
            float rg;
        };
        std::vector<PreparedTrack> active;
        size_t max_len = 0;

        for (const auto& t : tracks) {
            bool muted = t.at("muted").as_bool();
            bool solo = t.at("solo").as_bool();
            if (muted || (any_solo && !solo)) continue;

            double sr = t.at("sample_rate").as_num();
            float gain = static_cast<float>(t.at("gain").as_num());
            float pan = static_cast<float>(t.at("pan").as_num());
            auto [lg, rg] = audacity_pan_gains(gain, pan);

            const auto& chs = t.at("channels").as_arr();
            if (chs.empty()) continue;

            std::vector<float> ch0, ch1;
            for (const auto& x : chs[0].as_arr()) ch0.push_back(static_cast<float>(x.as_num()));
            ch0 = resample_linear_cpp(ch0, sr, out_rate);
            if (chs.size() >= 2) {
                for (const auto& x : chs[1].as_arr()) ch1.push_back(static_cast<float>(x.as_num()));
                ch1 = resample_linear_cpp(ch1, sr, out_rate);
            } else {
                ch1 = ch0;
            }
            max_len = std::max(max_len, std::max(ch0.size(), ch1.size()));
            active.push_back({std::move(ch0), std::move(ch1), lg, rg});
        }

        std::vector<float> out_l(max_len, 0.0f), out_r(max_len, 0.0f);
        for (const auto& tr : active) {
            for (size_t i = 0; i < tr.left.size(); ++i) out_l[i] += tr.left[i] * tr.lg;
            for (size_t i = 0; i < tr.right.size(); ++i) out_r[i] += tr.right[i] * tr.rg;
        }

        Json::Array interleaved;
        interleaved.reserve(max_len * 2);
        for (size_t i = 0; i < max_len; ++i) {
            interleaved.emplace_back(static_cast<double>(out_l[i]));
            interleaved.emplace_back(static_cast<double>(out_r[i]));
        }
        return Json(Json::Object{{"ok", true}, {"result", Json(std::move(interleaved))}});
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
