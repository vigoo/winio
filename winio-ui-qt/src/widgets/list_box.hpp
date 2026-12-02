#pragma once

#include "../common.hpp"
#include <QAbstractItemView>
#include <QListWidget>
#include <QListWidgetItem>
#include <QWidget>
#include <cstdint>
#include <memory>

STATIC_CAST_ASSERT(QListWidget, QWidget);

using QAbstractItemViewSelectionMode = QAbstractItemView::SelectionMode;

std::unique_ptr<QListWidget> new_list_widget(QWidget *parent);
void list_widget_connect_select(QListWidget &w, callback_fn_t<void()> callback,
                                std::uint8_t const *data);

void list_widget_set_plain_item(QListWidget &w, int i, QString const &text);
bool list_widget_set_selected(QListWidget &w, int i, bool selected);
void list_widget_set_rich_item(
    QListWidget &w, int i, bool insert_new, QString const &text,
    bool has_subtitle, QString const &subtitle, bool has_badge,
    QString const &badge, bool has_badge_color, std::uint8_t badge_r,
    std::uint8_t badge_g, std::uint8_t badge_b, std::uint8_t badge_a,
    bool has_text_color, std::uint8_t text_r, std::uint8_t text_g,
    std::uint8_t text_b, std::uint8_t text_a, bool has_meter,
    double meter_fraction, std::uint8_t meter_r, std::uint8_t meter_g,
    std::uint8_t meter_b, std::uint8_t meter_a, bool is_section_header,
    bool selectable, double custom_height);
