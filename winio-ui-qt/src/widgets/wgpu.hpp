#pragma once

#include "../common.hpp"
#include <QContextMenuEvent>
#include <QElapsedTimer>
#include <QEnterEvent>
#include <QFocusEvent>
#include <QImage>
#include <QKeyEvent>
#include <QMouseEvent>
#include <QOpenGLWidget>
#include <QPointer>
#include <QWheelEvent>
#include <QWidget>
#include <cstdint>
#include <memory>

using QtMouseButton = Qt::MouseButton;

struct WinioWgpuCanvas : QOpenGLWidget {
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

    QImage m_image;
    struct GlState;
    std::unique_ptr<GlState> m_gl;

    explicit WinioWgpuCanvas(QWidget *parent);
    ~WinioWgpuCanvas() override;

    void set_image(std::uint8_t const *data, int width, int height, int stride);
    void clear_image();

    bool set_dmabuf(int fd, int width, int height, int stride,
                    std::uint32_t fourcc);
    void clear_dmabuf();

    bool gl_ready() const;

protected:
    void paintEvent(QPaintEvent *event) override;
    void initializeGL() override;
    void paintGL() override;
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
    void paint_image();
    std::uint8_t next_click_count(QtMouseButton button, QPointF pos,
                                  bool is_dblclk);
};

std::unique_ptr<QWidget> new_wgpu_canvas(QWidget *parent);
double wgpu_canvas_pixel_ratio(QWidget const &w);
void wgpu_canvas_set_image(QWidget &w, std::uint8_t const *data,
                           std::uint32_t width, std::uint32_t height,
                           std::uint32_t stride);
void wgpu_canvas_clear_image(QWidget &w);
void wgpu_canvas_clear_dmabuf(QWidget &w);
bool wgpu_canvas_gl_ready(QWidget const &w);
bool wgpu_canvas_set_dmabuf(QWidget &w, int fd, std::uint32_t width,
                            std::uint32_t height, std::uint32_t stride,
                            std::uint32_t fourcc);

void wgpu_canvas_register_move_event(
    QWidget &w, callback_fn_t<void(double, double, std::uint8_t)> callback,
    std::uint8_t const *data);
void wgpu_canvas_register_enter_event(QWidget &w,
                                      callback_fn_t<void()> callback,
                                      std::uint8_t const *data);
void wgpu_canvas_register_leave_event(QWidget &w,
                                      callback_fn_t<void()> callback,
                                      std::uint8_t const *data);
void wgpu_canvas_register_press_event(
    QWidget &w,
    callback_fn_t<void(QtMouseButton, double, double, std::uint8_t,
                       std::uint8_t)>
        callback,
    std::uint8_t const *data);
void wgpu_canvas_register_release_event(
    QWidget &w,
    callback_fn_t<void(QtMouseButton, double, double, std::uint8_t,
                       std::uint8_t)>
        callback,
    std::uint8_t const *data);
void wgpu_canvas_register_wheel_event(
    QWidget &w,
    callback_fn_t<void(double, double, bool, double, double, std::uint8_t)>
        callback,
    std::uint8_t const *data);
void wgpu_canvas_register_key_down_event(
    QWidget &w, callback_fn_t<void(int, std::uint8_t, bool)> callback,
    std::uint8_t const *data);
void wgpu_canvas_register_key_up_event(
    QWidget &w, callback_fn_t<void(int, std::uint8_t)> callback,
    std::uint8_t const *data);
void wgpu_canvas_register_key_char_event(
    QWidget &w, callback_fn_t<void(QString const &)> callback,
    std::uint8_t const *data);
void wgpu_canvas_register_focus_in_event(QWidget &w,
                                         callback_fn_t<void()> callback,
                                         std::uint8_t const *data);
void wgpu_canvas_register_focus_out_event(QWidget &w,
                                          callback_fn_t<void()> callback,
                                          std::uint8_t const *data);
void wgpu_canvas_register_context_menu_event(
    QWidget &w, callback_fn_t<void(double, double)> callback,
    std::uint8_t const *data);
void wgpu_canvas_disconnect(QWidget &w);
