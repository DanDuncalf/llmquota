// The compact list's row: which two numbers a card shows. Mirrors
// src/ui/lib/compactRow.ts and rust/egui/src/compact.rs: the 5h session and
// the longer cap beside it (weekly, else monthly, else daily), or, for a card
// without plan windows, its metered headline (balance > credits > spend).
// Cards whose windows are pools of one length show their first two, tagged by
// the word where their labels differ.
#pragma once

#include <cstdint>
#include <string>
#include <utility>
#include <vector>

#include "core/model.hpp"

namespace lq {

enum class RowTone { Normal, Warn, Danger, Money };

struct RowValue {
    std::string tag;    // "5h", "wk", "mo", or a pool word
    std::string text;   // "71%" or "$3.18"
    RowTone tone = RowTone::Normal;
    std::string title;  // hover text: full label, exact use and reset
};

struct RowSummary {
    std::vector<RowValue> values;
    bool unavailable = false;  // every window unavailable, or none reported
};

// Used-% color: amber from 70%, red from 90%.
RowTone used_tone(double used_pct);
// A card with measurements whose every window is unavailable.
bool fully_unavailable(const CardGroup& g);
// The first word where two labels differ, each cut to 5 characters.
std::pair<std::string, std::string> distinct_words(const std::string& a, const std::string& b);
RowSummary row_summary(const CardSpec* spec, const CardGroup& g, std::int64_t now_epoch);

}  // namespace lq
