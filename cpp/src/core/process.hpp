// Starting other programs without a shell or console window.
#pragma once

#include <chrono>
#include <filesystem>
#include <optional>
#include <string>
#include <vector>

namespace lq {

// Start `exe args...` detached: no console, its own process group, stdio on
// the null device, never waited for (no zombie on POSIX).
bool spawn_detached(const std::filesystem::path& exe, const std::vector<std::string>& args, std::string* error);

// Run `exe args...` hidden and return its stdout when it exits 0 in time.
std::optional<std::string> run_capture(const std::filesystem::path& exe, const std::vector<std::string>& args,
                                       std::chrono::milliseconds timeout);

#ifdef _WIN32
// One argument quoted for CreateProcessW (CommandLineToArgvW rules).
std::wstring quote_windows_arg(const std::wstring& arg);
#endif

}  // namespace lq
