#pragma once
#include <mutex>

class wxCriticalSection {
public:
    std::mutex m;
};

class wxCriticalSectionLocker {
public:
    explicit wxCriticalSectionLocker(wxCriticalSection& cs) : lock(cs.m) {}
private:
    std::lock_guard<std::mutex> lock;
};
