#pragma once
#include "Internat.h"
#include <initializer_list>

struct EnumValueSymbol {
    TranslatableString msg;
    EnumValueSymbol(TranslatableString m) : msg(std::move(m)) {}
};

template <typename Enum>
class EnumSetting {
public:
    EnumSetting(const char*, std::initializer_list<EnumValueSymbol>, int defIdx,
                std::initializer_list<Enum>, const char*)
        : mDefault(static_cast<Enum>(defIdx)) {}
    Enum ReadEnum() const { return mDefault; }
private:
    Enum mDefault;
};
