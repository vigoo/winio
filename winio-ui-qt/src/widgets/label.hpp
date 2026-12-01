#pragma once

#include "../common.hpp"
#include "edit.hpp"
#include <QColor>
#include <QImage>
#include <QLabel>

STATIC_CAST_ASSERT(QLabel, QWidget);

std::unique_ptr<QLabel> new_label(QWidget *parent);

void label_connect_link_activated(QLabel &w, callback_fn_t<void()> callback,
                                  std::uint8_t const *data);

void label_set_image(QLabel &w, QImage const &image);
void label_clear_image(QLabel &w);

void label_set_font(QLabel &w, rust::Str family, double size,
                    std::uint16_t weight, bool italic);
std::uint16_t font_weight_numeric(QFont const &font);

bool label_elide_end(QLabel const &w);
void label_set_elide_end(QLabel &w, bool elide);
bool label_word_wrap(QLabel const &w);
void label_set_word_wrap(QLabel &w, bool wrap);
void label_set_text_color(QLabel &w, bool has_color, std::uint8_t r,
                          std::uint8_t g, std::uint8_t b, std::uint8_t a);
