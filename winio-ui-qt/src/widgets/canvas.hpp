#pragma once

#include "../common.hpp"
#include <QContextMenuEvent>
#include <QElapsedTimer>
#include <QEnterEvent>
#include <QFocusEvent>
#include <QGradient>
#include <QImage>
#include <QKeyEvent>
#include <QMouseEvent>
#include <QPaintEvent>
#include <QPainter>
#include <QPainterPath>
#include <QPointer>
#include <QWheelEvent>
#include <QWidget>
#include <cstdint>
#include <memory>

#include <winio-ui-qt/src/widgets/canvas.rs.h>

using QtMouseButton = Qt::MouseButton;
using QtSizeMode = Qt::SizeMode;

struct WinioCanvas : public QWidget {
    callback_t<void()> m_paint_callback;
    callback_t<void(double, double, std::uint8_t)> m_move_callback;
    callback_t<void()> m_enter_callback;
    callback_t<void()> m_leave_callback;
    callback_t<void(QtMouseButton, double, double, std::uint8_t, std::uint8_t)>
        m_press_callback;
    callback_t<void(QtMouseButton, double, double, std::uint8_t, std::uint8_t)>
        m_release_callback;
    callback_t<void(double, double, bool, double, double, std::uint8_t)>
        m_wheel_callback;
    callback_t<void(int, std::uint8_t, bool)> m_key_down_callback;
    callback_t<void(int, std::uint8_t)> m_key_up_callback;
    callback_t<void(QString const &)> m_key_char_callback;
    callback_t<void()> m_focus_in_callback;
    callback_t<void()> m_focus_out_callback;
    callback_t<void(double, double)> m_context_menu_callback;

    QElapsedTimer m_click_timer;
    QtMouseButton m_last_click_button = Qt::NoButton;
    QPointF m_last_click_pos;
    std::uint8_t m_click_count = 0;

    QImage m_buffer;

    WinioCanvas(QWidget *parent);
    ~WinioCanvas() override;

protected:
    void paintEvent(QPaintEvent *event) override;
    void mouseMoveEvent(QMouseEvent *event) override;
#if QT_VERSION >= QT_VERSION_CHECK(6, 0, 0)
    void enterEvent(QEnterEvent *event) override;
#else
    void enterEvent(QEvent *event) override;
#endif
    void leaveEvent(QEvent *event) override;
    void mousePressEvent(QMouseEvent *event) override;
    void mouseDoubleClickEvent(QMouseEvent *event) override;
    void mouseReleaseEvent(QMouseEvent *event) override;
    void wheelEvent(QWheelEvent *event) override;
    void keyPressEvent(QKeyEvent *event) override;
    void keyReleaseEvent(QKeyEvent *event) override;
    void focusInEvent(QFocusEvent *event) override;
    void focusOutEvent(QFocusEvent *event) override;
    void contextMenuEvent(QContextMenuEvent *event) override;

private:
    std::uint8_t next_click_count(QtMouseButton button, QPointF pos,
                                  bool is_dblclk);
};

std::unique_ptr<QWidget> new_canvas(QWidget *parent);
void canvas_register_move_event(
    QWidget &w, callback_fn_t<void(double, double, std::uint8_t)> callback,
    std::uint8_t const *data);
void canvas_register_enter_event(QWidget &w, callback_fn_t<void()> callback,
                                 std::uint8_t const *data);
void canvas_register_leave_event(QWidget &w, callback_fn_t<void()> callback,
                                 std::uint8_t const *data);
void canvas_register_press_event(
    QWidget &w,
    callback_fn_t<void(QtMouseButton, double, double, std::uint8_t,
                       std::uint8_t)>
        callback,
    std::uint8_t const *data);
void canvas_register_release_event(
    QWidget &w,
    callback_fn_t<void(QtMouseButton, double, double, std::uint8_t,
                       std::uint8_t)>
        callback,
    std::uint8_t const *data);
void canvas_register_wheel_event(
    QWidget &w,
    callback_fn_t<void(double, double, bool, double, double, std::uint8_t)>
        callback,
    std::uint8_t const *data);
void canvas_register_key_down_event(
    QWidget &w, callback_fn_t<void(int, std::uint8_t, bool)> callback,
    std::uint8_t const *data);
void canvas_register_key_up_event(
    QWidget &w, callback_fn_t<void(int, std::uint8_t)> callback,
    std::uint8_t const *data);
void canvas_register_key_char_event(
    QWidget &w, callback_fn_t<void(QString const &)> callback,
    std::uint8_t const *data);
void canvas_register_focus_in_event(QWidget &w, callback_fn_t<void()> callback,
                                    std::uint8_t const *data);
void canvas_register_focus_out_event(QWidget &w, callback_fn_t<void()> callback,
                                     std::uint8_t const *data);
void canvas_register_context_menu_event(
    QWidget &w, callback_fn_t<void(double, double)> callback,
    std::uint8_t const *data);
void canvas_disconnect(QWidget &w);
QRectF canvas_global_bounds(QWidget const &w);
void canvas_post_a11y_wake(rust::Fn<void(std::uint64_t)> callback,
                           std::uint64_t id);

std::unique_ptr<QPainter> canvas_new_painter(QWidget &w);
std::unique_ptr<QPainter> image_new_painter(QImage &image);
void painter_set_font(QPainter &p, rust::Str family, double size, bool italic,
                      std::uint16_t weight);
QSizeF painter_measure_text(QPainter &p, QRectF rect, rust::Str text);
void painter_draw_text(QPainter &p, QRectF rect, rust::Str text);

void painter_set_transform(QPainter &p, WTransform const &t);
WTransform painter_get_transform(QPainter const &p);
void painter_clear(QPainter &p, QColor const &color, double width,
                   double height);
void painter_push_clip(QPainter &p, QRectF const &rect);
void painter_pop_clip(QPainter &p);
void painter_set_smooth_pixmap_transform(QPainter &p, bool enabled);

void color_transparent(QColor &c) noexcept;
bool color_accent(QColor &c);

namespace rust {
template <> struct IsRelocatable<QBrush> : std::true_type {};
template <> struct IsRelocatable<QPen> : std::true_type {};
} // namespace rust

static_assert(sizeof(QBrush) == sizeof(std::size_t));
static_assert(sizeof(QPen) == sizeof(std::size_t));

inline QBrush new_brush(QColor const &c) { return QBrush(c); }
inline QPen new_pen(QBrush const &b, double width) { return QPen(b, width); }

inline void brush_drop(QBrush &b) noexcept { b.~QBrush(); }
inline void pen_drop(QPen &p) noexcept { p.~QPen(); }

std::unique_ptr<QGradient> new_gradient_linear(QPointF start, QPointF end);
std::unique_ptr<QGradient> new_gradient_radial(QPointF center, double radius,
                                               QPointF origin);

inline QBrush new_brush_gradient(QGradient const &g) { return QBrush(g); }
void brush_set_transform(QBrush &b, double m11, double m12, double m21,
                         double m22, double m31, double m32);

void painter_draw_image(QPainter &p, QRectF const &target, QImage const &image,
                        QRectF const &source);

std::unique_ptr<QPainterPath> new_path();
