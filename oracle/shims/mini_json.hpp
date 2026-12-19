#pragma once
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <iomanip>
#include <map>
#include <sstream>
#include <stdexcept>
#include <string>
#include <variant>
#include <vector>

// Minimal self-contained JSON value/parser/writer for C++ oracle binaries.
struct Json {
    using Object = std::map<std::string, Json>;
    using Array = std::vector<Json>;
    using Value = std::variant<std::nullptr_t, bool, double, std::string, Array, Object>;
    Value v{nullptr};

    Json() = default;
    Json(std::nullptr_t) : v(nullptr) {}
    Json(bool b) : v(b) {}
    Json(int i) : v(static_cast<double>(i)) {}
    Json(int64_t i) : v(static_cast<double>(i)) {}
    Json(unsigned int u) : v(static_cast<double>(u)) {}
    Json(double d) : v(d) {}
    Json(const char* s) : v(std::string(s)) {}
    Json(std::string s) : v(std::move(s)) {}
    Json(Array a) : v(std::move(a)) {}
    Json(Object o) : v(std::move(o)) {}

    bool is_obj() const { return std::holds_alternative<Object>(v); }
    bool is_arr() const { return std::holds_alternative<Array>(v); }
    bool is_num() const { return std::holds_alternative<double>(v); }
    bool is_str() const { return std::holds_alternative<std::string>(v); }
    bool is_bool() const { return std::holds_alternative<bool>(v); }

    const Object& as_obj() const { return std::get<Object>(v); }
    const Array& as_arr() const { return std::get<Array>(v); }
    double as_num() const { return std::get<double>(v); }
    int as_int() const { return static_cast<int>(std::get<double>(v)); }
    const std::string& as_str() const { return std::get<std::string>(v); }
    bool as_bool() const { return std::get<bool>(v); }

    bool has(const std::string& k) const { return is_obj() && as_obj().count(k) > 0; }
    const Json& at(const std::string& k) const { return as_obj().at(k); }

    static Json parse(const std::string& s) {
        size_t pos = 0;
        return parse_val(s, pos);
    }

    static std::string escape_str(const std::string& s) {
        std::string out;
        out.reserve(s.size() + 2);
        out.push_back('"');
        for (unsigned char c : s) {
            switch (c) {
                case '"': out += "\\\""; break;
                case '\\': out += "\\\\"; break;
                case '\b': out += "\\b"; break;
                case '\f': out += "\\f"; break;
                case '\n': out += "\\n"; break;
                case '\r': out += "\\r"; break;
                case '\t': out += "\\t"; break;
                default:
                    if (c < 0x20) {
                        char buf[8];
                        std::snprintf(buf, sizeof(buf), "\\u%04x", c);
                        out += buf;
                    } else {
                        out.push_back(static_cast<char>(c));
                    }
            }
        }
        out.push_back('"');
        return out;
    }

    static std::string format_double(double d) {
        if (std::isnan(d)) return "\"NaN\"";
        if (std::isinf(d)) return d > 0 ? "\"Inf\"" : "\"-Inf\"";
        if (d == 0.0) return "0";
        char buf[64];
        std::snprintf(buf, sizeof(buf), "%.17g", d);
        return std::string(buf);
    }

    std::string dump() const {
        if (std::holds_alternative<std::nullptr_t>(v)) return "null";
        if (is_bool()) return as_bool() ? "true" : "false";
        if (is_num()) return format_double(as_num());
        if (is_str()) return escape_str(as_str());
        if (is_arr()) {
            std::string out = "[";
            const auto& a = as_arr();
            for (size_t i = 0; i < a.size(); ++i) {
                if (i) out.push_back(',');
                out += a[i].dump();
            }
            out.push_back(']');
            return out;
        }
        std::string out = "{";
        bool first = true;
        for (const auto& kv : as_obj()) {
            if (!first) out.push_back(',');
            first = false;
            out += escape_str(kv.first);
            out.push_back(':');
            out += kv.second.dump();
        }
        out.push_back('}');
        return out;
    }

private:
    static void skip_ws(const std::string& s, size_t& pos) {
        while (pos < s.size() && (s[pos] == ' ' || s[pos] == '\t' || s[pos] == '\n' || s[pos] == '\r')) ++pos;
    }

    static std::string parse_str(const std::string& s, size_t& pos) {
        if (s[pos] != '"') throw std::runtime_error("Expected '\"'");
        ++pos;
        std::string out;
        while (pos < s.size() && s[pos] != '"') {
            if (s[pos] == '\\') {
                ++pos;
                char c = s[pos++];
                switch (c) {
                    case '"': out.push_back('"'); break;
                    case '\\': out.push_back('\\'); break;
                    case '/': out.push_back('/'); break;
                    case 'b': out.push_back('\b'); break;
                    case 'f': out.push_back('\f'); break;
                    case 'n': out.push_back('\n'); break;
                    case 'r': out.push_back('\r'); break;
                    case 't': out.push_back('\t'); break;
                    case 'u': {
                        unsigned int code = std::stoul(s.substr(pos, 4), nullptr, 16);
                        pos += 4;
                        if (code < 0x80) out.push_back(static_cast<char>(code));
                        else if (code < 0x800) {
                            out.push_back(static_cast<char>(0xC0 | (code >> 6)));
                            out.push_back(static_cast<char>(0x80 | (code & 0x3F)));
                        } else {
                            out.push_back(static_cast<char>(0xE0 | (code >> 12)));
                            out.push_back(static_cast<char>(0x80 | ((code >> 6) & 0x3F)));
                            out.push_back(static_cast<char>(0x80 | (code & 0x3F)));
                        }
                        break;
                    }
                    default: out.push_back(c); break;
                }
            } else {
                out.push_back(s[pos++]);
            }
        }
        ++pos; // closing quote
        return out;
    }

    static Json parse_val(const std::string& s, size_t& pos) {
        skip_ws(s, pos);
        if (pos >= s.size()) throw std::runtime_error("Unexpected EOF");
        char c = s[pos];
        if (c == '"') return Json(parse_str(s, pos));
        if (c == '[') {
            ++pos;
            Array arr;
            skip_ws(s, pos);
            if (pos < s.size() && s[pos] == ']') { ++pos; return Json(std::move(arr)); }
            while (pos < s.size()) {
                arr.push_back(parse_val(s, pos));
                skip_ws(s, pos);
                if (s[pos] == ',') { ++pos; continue; }
                if (s[pos] == ']') { ++pos; break; }
                throw std::runtime_error("Expected ',' or ']'");
            }
            return Json(std::move(arr));
        }
        if (c == '{') {
            ++pos;
            Object obj;
            skip_ws(s, pos);
            if (pos < s.size() && s[pos] == '}') { ++pos; return Json(std::move(obj)); }
            while (pos < s.size()) {
                skip_ws(s, pos);
                std::string k = parse_str(s, pos);
                skip_ws(s, pos);
                if (s[pos] != ':') throw std::runtime_error("Expected ':'");
                ++pos;
                obj.emplace(std::move(k), parse_val(s, pos));
                skip_ws(s, pos);
                if (s[pos] == ',') { ++pos; continue; }
                if (s[pos] == '}') { ++pos; break; }
                throw std::runtime_error("Expected ',' or '}'");
            }
            return Json(std::move(obj));
        }
        if (s.compare(pos, 4, "true") == 0) { pos += 4; return Json(true); }
        if (s.compare(pos, 5, "false") == 0) { pos += 5; return Json(false); }
        if (s.compare(pos, 4, "null") == 0) { pos += 4; return Json(nullptr); }
        char* endp = nullptr;
        double d = std::strtod(s.c_str() + pos, &endp);
        if (endp == s.c_str() + pos) throw std::runtime_error("Invalid number");
        pos = static_cast<size_t>(endp - s.c_str());
        return Json(d);
    }
};
