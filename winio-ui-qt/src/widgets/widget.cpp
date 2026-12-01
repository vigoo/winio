#include "widget.hpp"
#include <QApplication>
#include <QColor>
#include <QPalette>

static std::uint32_t pack_rgba(QColor const &c) noexcept {
    QColor rgb = c.toRgb();
    return (static_cast<std::uint32_t>(rgb.red()) << 24) |
           (static_cast<std::uint32_t>(rgb.green()) << 16) |
           (static_cast<std::uint32_t>(rgb.blue()) << 8) |
           static_cast<std::uint32_t>(rgb.alpha());
}

bool is_dark() {
    auto back = QApplication::palette().color(QPalette::Window);
    auto brightness =
        back.redF() * 0.299 + back.greenF() * 0.587 + back.blueF() * 0.114;
    return brightness < 0.5;
}

QtSystemPalette qt_system_palette() {
    auto p = QApplication::palette();
#if QT_VERSION >= QT_VERSION_CHECK(6, 6, 0)
    auto accent = p.color(QPalette::Accent);
#else
    auto accent = p.color(QPalette::Highlight);
#endif
    return QtSystemPalette{
        pack_rgba(p.color(QPalette::Window)),
        pack_rgba(p.color(QPalette::Base)),
        pack_rgba(p.color(QPalette::WindowText)),
        pack_rgba(p.color(QPalette::PlaceholderText)),
        pack_rgba(p.color(QPalette::Disabled, QPalette::WindowText)),
        pack_rgba(accent),
        pack_rgba(p.color(QPalette::Highlight)),
        pack_rgba(p.color(QPalette::HighlightedText)),
        pack_rgba(p.color(QPalette::Midlight)),
        pack_rgba(p.color(QPalette::Mid)),
    };
}

std::unique_ptr<QWidget> new_widget(QWidget *parent) {
    return std::make_unique<QWidget>(parent);
}

QPointer<QWidget> widget_weak(QWidget *w) { return QPointer(w); }
