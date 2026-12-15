#include "sxtwl.h"
#include <cstdint>
#include <memory>

extern "C" {

struct SxtwlLunarResult {
    int32_t valid;
    int32_t year;
    int32_t month;
    int32_t day;
    int32_t leap;
    int32_t has_jieqi;
    int32_t jieqi;
};

SxtwlLunarResult omarchy_sxtwl_from_solar(int32_t year, int32_t month, int32_t day) {
    SxtwlLunarResult out{0, 0, 0, 0, 0, 0, 0};
    if (year < 1900 || year > 2100 || month < 1 || month > 12 || day < 1 || day > 31) {
        return out;
    }
    std::unique_ptr<Day> lunar(sxtwl::fromSolar(year, month, day));
    if (!lunar) {
        return out;
    }
    out.valid = 1;
    out.year = lunar->getLunarYear(true);
    out.month = lunar->getLunarMonth();
    out.day = lunar->getLunarDay();
    out.leap = lunar->isLunarLeap() ? 1 : 0;
    out.has_jieqi = lunar->hasJieQi() ? 1 : 0;
    out.jieqi = out.has_jieqi ? static_cast<int32_t>(lunar->getJieQi()) : -1;
    return out;
}

} // extern "C"
