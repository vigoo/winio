#include "scroll_view.hpp"
#include <QScrollBar>

std::unique_ptr<QScrollArea> new_scroll_area(QWidget *parent) {
    return std::make_unique<QScrollArea>(parent);
}

void scroll_area_pos(const QScrollArea &w, int &x, int &y) {
    x = w.horizontalScrollBar() ? w.horizontalScrollBar()->value() : 0;
    y = w.verticalScrollBar() ? w.verticalScrollBar()->value() : 0;
}

void scroll_area_set_pos(QScrollArea &w, int x, int y) {
    if (auto *hbar = w.horizontalScrollBar()) {
        hbar->setValue(x);
    }
    if (auto *vbar = w.verticalScrollBar()) {
        vbar->setValue(y);
    }
}

void scroll_area_viewport_size(const QScrollArea &w, int &width, int &height) {
    if (auto *vp = w.viewport()) {
        width = std::max(0, vp->width());
        height = std::max(0, vp->height());
    } else {
        width = std::max(0, w.width());
        height = std::max(0, w.height());
    }
}

void scroll_area_connect_scroll(QScrollArea &w, callback_fn_t<void()> callback,
                                std::uint8_t const *data) {
    if (auto *hbar = w.horizontalScrollBar()) {
        QObject::connect(hbar, &QScrollBar::valueChanged, &w,
                         [callback, data](int) { callback(data); });
    }
    if (auto *vbar = w.verticalScrollBar()) {
        QObject::connect(vbar, &QScrollBar::valueChanged, &w,
                         [callback, data](int) { callback(data); });
    }
}

void scroll_area_disconnect_scroll(QScrollArea &w) {
    if (auto *hbar = w.horizontalScrollBar()) {
        QObject::disconnect(hbar, &QScrollBar::valueChanged, &w, nullptr);
    }
    if (auto *vbar = w.verticalScrollBar()) {
        QObject::disconnect(vbar, &QScrollBar::valueChanged, &w, nullptr);
    }
}
