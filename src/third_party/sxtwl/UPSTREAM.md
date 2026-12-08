Source: https://github.com/yuangu/sxtwl_cpp (master archive, retrieved 2026-12-08).
License: BSD-3-Clause; see LICENSE.

Only the C++ sources and headers from src/ are vendored. No language bindings
or runtime downloads are used.

Local change: Day::fromSolar and Day::fromLunar use stack storage for their
temporary Time object to avoid leaking one allocation per date conversion.
