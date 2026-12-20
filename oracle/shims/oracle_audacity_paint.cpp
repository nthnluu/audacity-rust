// Upstream C++ Reference Oracle for Audacity 3.7.9 Waveform & Spectrogram paint math:
// Compiles unmodified upstream Audacity 3.7.9 files:
//   - libraries/lib-wave-track-paint/PixelSampleMapper.cpp
//   - libraries/lib-wave-track-paint/waveform/WaveData.cpp
//   - libraries/lib-fft/RealFFTf.cpp
//   - libraries/lib-fft/FFT.cpp

#include "FFT.h"
#include "WaveData.h"
#include "mini_json.hpp"

#include <algorithm>
#include <cmath>
#include <iostream>
#include <string>
#include <vector>

static Json handle_case(const Json& req) {
    const std::string op = req.at("op").as_str();
    const Json& args = req.at("args");

    if (op == "waveform_columns") {
        std::vector<float> samples;
        for (const auto& x : args.at("samples").as_arr())
            samples.push_back(static_cast<float>(x.as_num()));
        double sr = args.at("sample_rate").as_num();
        double hpos = args.at("hpos").as_num();
        double zoom = args.at("zoom").as_num();
        int width = args.at("width").as_int();

        WaveformDisplay disp(width);
        disp.Allocate();
        std::vector<WaveDisplayColumn> cols;
        cols.reserve(static_cast<size_t>(width));

        for (int x = 0; x < width; ++x) {
            double t0 = hpos + static_cast<double>(x) / zoom;
            double t1 = hpos + static_cast<double>(x + 1) / zoom;
            long long i0 = static_cast<long long>(std::floor(t0 * sr));
            long long i1 = static_cast<long long>(std::ceil(t1 * sr));
            if (i1 <= 0 || i0 >= static_cast<long long>(samples.size()) || samples.empty()) {
                cols.push_back(WaveDisplayColumn{0.0f, 0.0f, 0.0f});
                continue;
            }
            size_t s0 = static_cast<size_t>(std::max<long long>(0, i0));
            size_t s1 = static_cast<size_t>(
                std::min<long long>(static_cast<long long>(samples.size()), std::max<long long>(i0 + 1, i1)));
            float mn = samples[s0];
            float mx = samples[s0];
            double sumsq = 0.0;
            for (size_t i = s0; i < s1; ++i) {
                float v = samples[i];
                if (v < mn) mn = v;
                if (v > mx) mx = v;
                sumsq += static_cast<double>(v) * static_cast<double>(v);
            }
            float rms = static_cast<float>(std::sqrt(sumsq / static_cast<double>(s1 - s0)));
            cols.push_back(WaveDisplayColumn{mn, mx, rms});
        }
        disp.AppendColumns(cols.data(), cols.data() + cols.size());

        Json::Array flat;
        flat.reserve(static_cast<size_t>(width) * 3);
        for (int x = 0; x < width; ++x) {
            flat.emplace_back(static_cast<double>(disp.columns[x].min));
            flat.emplace_back(static_cast<double>(disp.columns[x].max));
            flat.emplace_back(static_cast<double>(disp.columns[x].rms));
        }
        return Json(Json::Object{{"ok", true}, {"result", Json(std::move(flat))}});
    }

    if (op == "spectrogram_norm_db") {
        std::vector<float> power;
        for (const auto& x : args.at("power").as_arr())
            power.push_back(static_cast<float>(x.as_num()));
        double gain_db = args.at("gain_db").as_num();
        double range_db = args.at("range_db").as_num();
        Json::Array out;
        out.reserve(power.size());
        for (float p : power) {
            double db = (p > 1e-20f) ? (10.0 * std::log10(static_cast<double>(p)) + gain_db) : -200.0;
            double norm = (db + range_db) / range_db;
            norm = std::max(0.0, std::min(1.0, norm));
            out.emplace_back(norm);
        }
        return Json(Json::Object{{"ok", true}, {"result", Json(std::move(out))}});
    }

    if (op == "spectrogram_stft_tile") {
        std::vector<float> samples;
        for (const auto& x : args.at("samples").as_arr())
            samples.push_back(static_cast<float>(x.as_num()));
        double sr = args.at("sample_rate").as_num();
        double hpos = args.at("hpos").as_num();
        double zoom = args.at("zoom").as_num();
        int width = args.at("width").as_int();
        int height = args.at("height").as_int();
        size_t fft_len = static_cast<size_t>(args.at("fft_size").as_int());
        size_t half = fft_len / 2;

        std::vector<float> frame(fft_len, 0.0f);
        std::vector<float> ps(half + 1, 0.0f);
        Json::Array out;
        out.reserve(static_cast<size_t>(width) * static_cast<size_t>(height));

        for (int x = 0; x < width; ++x) {
            double t = hpos + static_cast<double>(x) / zoom;
            long long center = static_cast<long long>(std::llround(t * sr));
            long long start = center - static_cast<long long>(half);
            for (size_t i = 0; i < fft_len; ++i) {
                long long idx = start + static_cast<long long>(i);
                frame[i] = (idx >= 0 && idx < static_cast<long long>(samples.size()))
                               ? samples[static_cast<size_t>(idx)]
                               : 0.0f;
            }
            // Calls unmodified upstream Audacity 3.7.9 FFT.cpp + RealFFTf.cpp!
            NewWindowFunc(eWinFuncHann, fft_len, false, frame.data());
            PowerSpectrum(fft_len, frame.data(), ps.data());
            for (int y = 0; y < height; ++y) {
                double frac = 1.0 - static_cast<double>(y) / static_cast<double>(std::max(1, height));
                size_t bin = std::min(half - 1, static_cast<size_t>(frac * static_cast<double>(half)));
                float p = ps[bin];
                double db = (p > 1e-20f) ? (10.0 * std::log10(static_cast<double>(p)) + 20.0) : -200.0;
                double norm = std::max(0.0, std::min(1.0, (db + 80.0) / 80.0));
                out.emplace_back(norm);
            }
        }
        return Json(Json::Object{{"ok", true}, {"result", Json(std::move(out))}});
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
