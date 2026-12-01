#include "splitter.hpp"

#include <QLayout>
#include <QList>
#include <QSplitterHandle>

std::unique_ptr<QSplitter> new_splitter(QWidget *parent, bool vertical) {
    auto splitter = std::make_unique<QSplitter>(
        vertical ? Qt::Vertical : Qt::Horizontal,
        parent
    );
    splitter->resize(0, 0);
    splitter->setChildrenCollapsible(false);
    splitter->setOpaqueResize(true);
    return splitter;
}

void splitter_add_widget(QSplitter &splitter, QWidget *widget) {
    splitter.addWidget(widget);
    int idx = splitter.indexOf(widget);
    if (idx >= 0) {
        splitter.setCollapsible(idx, false);
    }
}

void splitter_set_sizes(QSplitter &splitter, int first, int second) {
    QList<int> sizes;
    sizes << std::max(0, first) << std::max(0, second);
    splitter.setSizes(sizes);
    if (auto *l = splitter.layout()) {
        l->activate();
    }
}

int splitter_first_size(const QSplitter &splitter) {
    QList<int> sizes = splitter.sizes();
    if (sizes.size() >= 1) {
        return sizes[0];
    }
    return 0;
}

int splitter_second_size(const QSplitter &splitter) {
    QList<int> sizes = splitter.sizes();
    if (sizes.size() >= 2) {
        return sizes[1];
    }
    return 0;
}

int splitter_handle_width(const QSplitter &splitter) {
    return std::max(0, splitter.handleWidth());
}

void splitter_activate_layout(QSplitter &splitter) {
    if (auto *l = splitter.layout()) {
        l->activate();
    }
}

void splitter_set_pane_min_size(QWidget &pane, bool vertical, int min_px) {
    int clamped = std::max(0, min_px);
    if (vertical) {
        pane.setMinimumHeight(clamped);
    } else {
        pane.setMinimumWidth(clamped);
    }
}

void splitter_set_handle_enabled(QSplitter &splitter, bool enabled) {
    if (auto *handle = splitter.handle(1)) {
        handle->setEnabled(enabled);
    }
}

void splitter_connect_moved(
    QSplitter &splitter,
    callback_fn_t<void()> callback,
    std::uint8_t const *data
) {
    QObject::connect(
        &splitter,
        &QSplitter::splitterMoved,
        &splitter,
        [callback, data](int, int) { callback(data); }
    );
}

void splitter_disconnect_moved(QSplitter &splitter) {
    QObject::disconnect(&splitter, &QSplitter::splitterMoved, &splitter, nullptr);
}
