#include "widget.hpp"
#include <QApplication>
#include <QColor>
#include <QCursor>
#include <QDialog>
#include <QPalette>
#include <QPixmap>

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

void widget_set_cursor(QWidget &w, std::int32_t shape) {
    Qt::CursorShape qt_shape = Qt::ArrowCursor;
    switch (shape) {
    case 0:
        qt_shape = Qt::ArrowCursor;
        break;
    case 1:
        qt_shape = Qt::PointingHandCursor;
        break;
    case 2:
        qt_shape = Qt::OpenHandCursor;
        break;
    case 3:
        qt_shape = Qt::ClosedHandCursor;
        break;
    case 4:
        qt_shape = Qt::CrossCursor;
        break;
    case 5:
        qt_shape = Qt::IBeamCursor;
        break;
    case 6:
        qt_shape = Qt::SizeHorCursor;
        break;
    case 7:
        qt_shape = Qt::SizeVerCursor;
        break;
    case 8:
        qt_shape = Qt::SizeFDiagCursor;
        break;
    case 9:
        qt_shape = Qt::SizeBDiagCursor;
        break;
    case 10:
        qt_shape = Qt::SizeAllCursor;
        break;
    case 11:
        qt_shape = Qt::ForbiddenCursor;
        break;
    default:
        qt_shape = Qt::ArrowCursor;
        break;
    }
    w.setCursor(QCursor(qt_shape));
}

void widget_set_mouse_capture(QWidget &w, bool capture) {
    if (QGuiApplication::platformName() == QLatin1String("wayland")) {
        return;
    }
    if (capture) {
        w.grabMouse();
    } else if (QWidget::mouseGrabber() == &w) {
        w.releaseMouse();
    }
}

void widget_set_focus(QWidget &w) { w.setFocus(); }

bool widget_grab_png(QWidget &w, rust::Str path) {
    QPixmap pix = w.grab();
    if (pix.isNull()) {
        return false;
    }
    return pix.save(
        QString::fromUtf8(path.data(), static_cast<int>(path.size())), "PNG");
}

bool app_grab_active_dialog_png(rust::Str path) {
    QWidget *target = QApplication::activeModalWidget();
    if (!target) {
        const auto widgets = QApplication::topLevelWidgets();
        for (auto it = widgets.rbegin(); it != widgets.rend(); ++it) {
            if (auto *dlg = qobject_cast<QDialog *>(*it);
                dlg && dlg->isVisible()) {
                target = dlg;
                break;
            }
        }
    }
    if (!target) {
        return false;
    }
    QPixmap pix = target->grab();
    if (pix.isNull()) {
        return false;
    }
    return pix.save(
        QString::fromUtf8(path.data(), static_cast<int>(path.size())), "PNG");
}
