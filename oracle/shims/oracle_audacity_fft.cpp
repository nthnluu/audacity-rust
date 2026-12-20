// Standalone C++ Reference Oracle for Audacity 3.7.9 libraries/lib-fft.
// Compiled directly against unmodified upstream Audacity 3.7.9 C++ sources.

#include "mini_json.hpp"
#include "Internat.h"

#include "FFT.h"
#include "RealFFTf.h"
#include "Spectrum.h"

#include <cmath>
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

static Json handle_case(const Json& req) {
    const std::string op = req.at("op").as_str();
    const Json& args = req.at("args");

    if (op == "power_spectrum") {
        auto input = read_f32_vec(args.at("samples"));
        size_t n = input.size();
        std::vector<float> out(n / 2 + 1, 0.0f);
        PowerSpectrum(n, input.data(), out.data());
        return Json(Json::Object{{"ok", true}, {"result", f32_vec_to_json(out)}});
    }

    if (op == "real_fft") {
        auto input = read_f32_vec(args.at("samples"));
        size_t n = input.size();
        std::vector<float> re(n, 0.0f), im(n, 0.0f);
        RealFFT(n, input.data(), re.data(), im.data());
        std::vector<float> interleaved;
        interleaved.reserve(2 * n);
        for (size_t i = 0; i < n; ++i) {
            interleaved.push_back(re[i]);
            interleaved.push_back(im[i]);
        }
        return Json(Json::Object{{"ok", true}, {"result", f32_vec_to_json(interleaved)}});
    }

    if (op == "inverse_real_fft") {
        auto re = read_f32_vec(args.at("real"));
        auto im = read_f32_vec(args.at("imag"));
        size_t n = args.at("n").as_int();
        std::vector<float> out(n, 0.0f);
        InverseRealFFT(n, re.data(), im.empty() ? nullptr : im.data(), out.data());
        return Json(Json::Object{{"ok", true}, {"result", f32_vec_to_json(out)}});
    }

    if (op == "complex_fft") {
        bool inv = args.at("inverse").as_bool();
        auto re_in = read_f32_vec(args.at("real"));
        auto im_in = args.has("imag") ? read_f32_vec(args.at("imag")) : std::vector<float>{};
        size_t n = re_in.size();
        std::vector<float> re_out(n, 0.0f), im_out(n, 0.0f);
        FFT(n, inv, re_in.data(), im_in.empty() ? nullptr : im_in.data(), re_out.data(), im_out.data());
        std::vector<float> interleaved;
        interleaved.reserve(2 * n);
        for (size_t i = 0; i < n; ++i) {
            interleaved.push_back(re_out[i]);
            interleaved.push_back(im_out[i]);
        }
        return Json(Json::Object{{"ok", true}, {"result", f32_vec_to_json(interleaved)}});
    }

    if (op == "window_func") {
        int wf = args.at("func").as_int();
        auto data = read_f32_vec(args.at("samples"));
        WindowFunc(wf, data.size(), data.data());
        return Json(Json::Object{{"ok", true}, {"result", f32_vec_to_json(data)}});
    }

    if (op == "new_window_func") {
        int wf = args.at("func").as_int();
        bool extra = args.at("extra_sample").as_bool();
        auto data = read_f32_vec(args.at("samples"));
        NewWindowFunc(wf, data.size(), extra, data.data());
        return Json(Json::Object{{"ok", true}, {"result", f32_vec_to_json(data)}});
    }

    if (op == "derivative_window_func") {
        int wf = args.at("func").as_int();
        bool extra = args.at("extra_sample").as_bool();
        auto data = read_f32_vec(args.at("samples"));
        DerivativeOfWindowFunc(wf, data.size(), extra, data.data());
        return Json(Json::Object{{"ok", true}, {"result", f32_vec_to_json(data)}});
    }

    if (op == "window_func_name") {
        int wf = args.at("func").as_int();
        return Json(Json::Object{{"ok", true}, {"result", WindowFuncName(wf).Translation()}});
    }

    if (op == "compute_spectrum") {
        auto data = read_f32_vec(args.at("samples"));
        size_t win_size = static_cast<size_t>(args.at("window_size").as_int());
        bool autocorr = args.at("autocorrelation").as_bool();
        int wf = args.at("window_func").as_int();
        std::vector<float> out(win_size / 2, 0.0f);
        bool ok = ComputeSpectrum(data.data(), data.size(), win_size, out.data(), autocorr, wf);
        if (!ok) {
            return Json(Json::Object{{"ok", false}, {"error", "width_too_small"}});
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
