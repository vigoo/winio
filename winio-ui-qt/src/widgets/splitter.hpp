#pragma once

#include "../common.hpp"
#include <QSplitter>

STATIC_CAST_ASSERT(QSplitter, QWidget);

std::unique_ptr<QSplitter> new_splitter(QWidget *parent, bool vertical);
void splitter_add_widget(QSplitter &splitter, QWidget *widget);
void splitter_set_sizes(QSplitter &splitter, int first, int second);
int splitter_first_size(const QSplitter &splitter);
int splitter_second_size(const QSplitter &splitter);
int splitter_handle_width(const QSplitter &splitter);
void splitter_activate_layout(QSplitter &splitter);
void splitter_set_pane_min_size(QWidget &pane, bool vertical, int min_px);
void splitter_set_handle_enabled(QSplitter &splitter, bool enabled);
void splitter_connect_moved(
    QSplitter &splitter,
    callback_fn_t<void()> callback,
    std::uint8_t const *data
);
void splitter_disconnect_moved(QSplitter &splitter);
