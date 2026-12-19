#pragma once
#include <algorithm>
#include <cassert>
#include <cstdint>

#ifndef wxMax
#define wxMax(a, b) ((a) > (b) ? (a) : (b))
#endif

#ifndef wxMin
#define wxMin(a, b) ((a) < (b) ? (a) : (b))
#endif

#ifndef wxASSERT
#define wxASSERT(cond) assert(cond)
#endif

#ifndef wxASSERT_MSG
#define wxASSERT_MSG(cond, msg) assert((cond) && (msg))
#endif

#ifndef wxT
#define wxT(x) x
#endif

#ifndef WXUNUSED
#define WXUNUSED(identifier) /* identifier */
#endif

#ifndef wxOVERRIDE
#define wxOVERRIDE override
#endif
