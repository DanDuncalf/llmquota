// A system notification for a new alert, without a toolkit: a toast through
// PowerShell on Windows, osascript on macOS, notify-send on
// Linux. The text goes through an environment variable, never a command line,
// so nothing in it is ever run.
#pragma once

#include <string>

namespace lq {

void notify(const std::string& text);

}  // namespace lq
