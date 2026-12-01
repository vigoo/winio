#include "popover.hpp"
#include "winio-ui-qt/src/widgets/popover.rs.h"
#include <QGuiApplication>
#include <QPainter>
#include <QPalette>
#include <QScreen>
#include <QTimer>

WinioPopover::WinioPopover(QWidget *owner)
    : QWidget(owner, Qt::Popup | Qt::FramelessWindowHint),
      m_dismiss_callback(std::nullopt), m_shown(false), m_show_gen(0),
      m_alive(std::make_shared<bool>(true)) {
    setAttribute(Qt::WA_StyledBackground, true);
}

WinioPopover::~WinioPopover() { *m_alive = false; }

void WinioPopover::paintEvent(QPaintEvent *event) {
    QWidget::paintEvent(event);
    QPainter painter(this);
    painter.setRenderHint(QPainter::Antialiasing, true);
    QRectF r = rect();
    r.adjust(0.5, 0.5, -0.5, -0.5);
    painter.setBrush(palette().color(QPalette::Window));
    painter.setPen(palette().color(QPalette::Mid));
    painter.drawRoundedRect(r, 6.0, 6.0);
}

void WinioPopover::hideEvent(QHideEvent *event) {
    QWidget::hideEvent(event);
    if (m_shown) {
        m_shown = false;
        if (m_dismiss_callback) {
            auto [callback, data] = *m_dismiss_callback;
            auto alive = m_alive;
            const auto gen = m_show_gen;
            QTimer::singleShot(0, this, [this, alive, gen, callback, data]() {
                if (*alive && m_show_gen == gen && !m_shown) {
                    callback(data);
                }
            });
        }
    }
}

std::unique_ptr<QWidget> new_popover(QWidget *owner) {
    return std::make_unique<WinioPopover>(owner);
}

void popover_register_dismiss_event(QWidget &p, callback_fn_t<void()> callback,
                                    std::uint8_t const *data) {
    static_cast<WinioPopover &>(p).m_dismiss_callback =
        std::make_tuple(std::move(callback), data);
}

void popover_destroy(QWidget &p) {
    auto &wp = static_cast<WinioPopover &>(p);
    *wp.m_alive = false;
    wp.m_shown = false;
    wp.m_dismiss_callback = std::nullopt;
    wp.hide();
    wp.deleteLater();
}

PopoverMetrics popover_anchor_metrics(QWidget *anchor, double x, double y,
                                      double w, double h) {
    QPoint top_left(qRound(x), qRound(y));
    QPoint global_tl = anchor ? anchor->mapToGlobal(top_left) : top_left;
    QPoint global_center(global_tl.x() + qRound(w * 0.5),
                         global_tl.y() + qRound(h * 0.5));
    QScreen *screen = QGuiApplication::screenAt(global_center);
    if (!screen && anchor) {
        screen = anchor->screen();
    }
    if (!screen) {
        screen = QGuiApplication::primaryScreen();
    }
    QRect avail = screen ? screen->availableGeometry() : QRect(0, 0, 1280, 720);
    return PopoverMetrics{
        static_cast<double>(global_tl.x()),
        static_cast<double>(global_tl.y()),
        static_cast<double>(avail.x()),
        static_cast<double>(avail.y()),
        static_cast<double>(avail.width()),
        static_cast<double>(avail.height()),
    };
}

void popover_show_at(QWidget &p, QWidget *anchor, int x, int y, int w, int h) {
    auto &wp = static_cast<WinioPopover &>(p);
    ++wp.m_show_gen;
    if (wp.isVisible()) {
        // Suppress dismiss callback while re-anchoring so Wayland xdg_popup
        // repositions cleanly without emitting a spurious `Dismissed`.
        wp.m_shown = false;
        wp.hide();
    }
    if (anchor) {
        if (auto *top = anchor->window()) {
            if (auto *top_wh = top->windowHandle()) {
                wp.winId();
                if (auto *pop_wh = wp.windowHandle()) {
                    pop_wh->setTransientParent(top_wh);
                }
            }
        }
    }
    wp.setGeometry(x, y, w, h);
    wp.m_shown = true;
    wp.show();
    wp.raise();
}

void popover_hide(QWidget &p) { p.hide(); }

bool popover_is_shown(QWidget const &p) { return p.isVisible(); }
