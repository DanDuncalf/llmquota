#include "core/notify.hpp"

#include <cstdlib>
#include <filesystem>
#include <mutex>
#include <string>

#include "core/process.hpp"

#ifdef _WIN32
#include <windows.h>
#endif

namespace lq {

namespace {
void set_env(const char* name, const std::string& value) {
#ifdef _WIN32
    const int n = MultiByteToWideChar(CP_UTF8, 0, value.c_str(), -1, nullptr, 0);
    std::wstring w(static_cast<std::size_t>(n > 0 ? n : 1), L'\0');
    MultiByteToWideChar(CP_UTF8, 0, value.c_str(), -1, w.data(), n);
    std::wstring wname(name, name + std::char_traits<char>::length(name));
    SetEnvironmentVariableW(wname.c_str(), w.c_str());
#else
    setenv(name, value.c_str(), 1);
#endif
}
}  // namespace

void notify(const std::string& text) {
    // The child reads the text from LQ_NOTIFY; the scripts below are constant.
    static std::mutex m;
    std::lock_guard lock(m);
    set_env("LQ_NOTIFY", text);
    std::string err;
#ifdef _WIN32
    const char* script =
        "[Windows.UI.Notifications.ToastNotificationManager,Windows.UI.Notifications,ContentType=WindowsRuntime]>$null;"
        "$x=[Windows.UI.Notifications.ToastNotificationManager]::GetTemplateContent(4);"
        "$x.GetElementsByTagName('text').Item(0).AppendChild($x.CreateTextNode($env:LQ_NOTIFY))>$null;"
        "[Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier("
        "'{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\WindowsPowerShell\\v1.0\\powershell.exe')"
        ".Show([Windows.UI.Notifications.ToastNotification]::new($x))";
    const char* root = std::getenv("SystemRoot");
    const std::filesystem::path ps = std::filesystem::path(root ? root : "C:\\Windows") / "System32" / "WindowsPowerShell" / "v1.0" / "powershell.exe";
    spawn_detached(ps, {"-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", script}, &err);
#elif defined(__APPLE__)
    spawn_detached("/usr/bin/osascript", {"-e", "display notification (system attribute \"LQ_NOTIFY\") with title \"LLMQuota\""}, &err);
#else
    for (const char* exe : {"/usr/bin/notify-send", "/usr/local/bin/notify-send"}) {
        if (std::filesystem::exists(exe)) {
            spawn_detached(exe, {"--app-name=LLMQuota", "LLMQuota", text}, &err);
            break;
        }
    }
#endif
}

}  // namespace lq
