#pragma once

#include "../common.hpp"
#include <QScrollArea>

using QtScrollBarPolicy = Qt::ScrollBarPolicy;

STATIC_CAST_ASSERT(QScrollArea, QWidget);

std::unique_ptr<QScrollArea> new_scroll_area(QWidget *parent);
void scroll_area_pos(const QScrollArea &w, int &x, int &y);
void scroll_area_set_pos(QScrollArea &w, int x, int y);
void scroll_area_viewport_size(const QScrollArea &w, int &width, int &height);
void scroll_area_connect_scroll(QScrollArea &w, callback_fn_t<void()> callback,
                                std::uint8_t const *data);
void scroll_area_disconnect_scroll(QScrollArea &w);
