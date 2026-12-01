#pragma once

#include "../common.hpp"
#include <QHideEvent>
#include <QPaintEvent>
#include <QWidget>
#include <QWindow>
#include <cstdint>
#include <memory>

struct PopoverMetrics;

struct WinioPopover : public QWidget {
    callback_t<void()> m_dismiss_callback;
    bool m_shown;
    std::uint64_t m_show_gen;
    std::shared_ptr<bool> m_alive;

    explicit WinioPopover(QWidget *owner);
    ~WinioPopover() override;

protected:
    void paintEvent(QPaintEvent *event) override;
    void hideEvent(QHideEvent *event) override;
};

std::unique_ptr<QWidget> new_popover(QWidget *owner);

void popover_register_dismiss_event(QWidget &p, callback_fn_t<void()> callback,
                                    std::uint8_t const *data);
void popover_destroy(QWidget &p);
PopoverMetrics popover_anchor_metrics(QWidget *anchor, double x, double y,
                                      double w, double h);
void popover_show_at(QWidget &p, QWidget *anchor, int x, int y, int w, int h);
void popover_hide(QWidget &p);
bool popover_is_shown(QWidget const &p);
