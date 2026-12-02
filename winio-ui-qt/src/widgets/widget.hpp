#pragma once

#include "../common.hpp"
#include <QPointer>
#include <QString>
#include <QWidget>
#include <cstdint>
#include <memory>
#include <rust/cxx.h>

struct QtSystemPalette {
    std::uint32_t window_background;
    std::uint32_t control_background;
    std::uint32_t text;
    std::uint32_t secondary_text;
    std::uint32_t disabled_text;
    std::uint32_t accent;
    std::uint32_t selection_background;
    std::uint32_t selection_text;
    std::uint32_t separator;
    std::uint32_t border;
};

namespace rust {
template <> struct IsRelocatable<QtSystemPalette> : std::true_type {};
} // namespace rust

bool is_dark();
QtSystemPalette qt_system_palette();

std::unique_ptr<QWidget> new_widget(QWidget *parent);

using QWidgetPointer = QPointer<QWidget>;

namespace rust {
template <> struct IsRelocatable<QWidgetPointer> : std::true_type {};
} // namespace rust

static_assert(sizeof(QWidgetPointer) == 2 * sizeof(std::size_t));

QWidgetPointer widget_weak(QWidget *w);
void widget_set_cursor(QWidget &w, std::int32_t shape);
void widget_set_mouse_capture(QWidget &w, bool capture);
void widget_set_focus(QWidget &w);
bool widget_grab_png(QWidget &w, rust::Str path);
bool app_grab_active_dialog_png(rust::Str path);
