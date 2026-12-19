#pragma once
#include <wx/defs.h>
#include <cstdio>
#include <string>

struct TranslatableString {
    std::string text;
    TranslatableString() = default;
    TranslatableString(const char* s) : text(s ? s : "") {}
    TranslatableString(std::string s) : text(std::move(s)) {}
    TranslatableString Format(const TranslatableString& a, int b) const {
        char buf[128];
        std::snprintf(buf, sizeof(buf), "%s%d", a.text.c_str(), b);
        return TranslatableString(buf);
    }
    const std::string& Translation() const { return text; }
};

inline TranslatableString XO(const char* s) { return TranslatableString(s); }
inline TranslatableString XC(const char* s, const char*) { return TranslatableString(s); }
inline TranslatableString Verbatim(const char* s) { return TranslatableString(s); }
