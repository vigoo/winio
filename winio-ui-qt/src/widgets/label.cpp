#include "label.hpp"
#include <QApplication>
#include <QEvent>
#include <QFontMetrics>
#include <QPainter>
#include <QPalette>
#include <QPixmap>
#include <QStyle>

namespace {

QFont::Weight qt_weight_from_numeric(std::uint16_t weight) {
#if QT_VERSION >= QT_VERSION_CHECK(6, 0, 0)
    if (weight < 350) {
        return QFont::Light;
    } else if (weight < 450) {
        return QFont::Normal;
    } else if (weight < 550) {
        return QFont::Medium;
    } else if (weight < 650) {
        return QFont::DemiBold;
    } else {
        return QFont::Bold;
    }
#else
    if (weight < 350) {
        return QFont::Light;
    } else if (weight < 450) {
        return QFont::Normal;
    } else if (weight < 550) {
        return QFont::Medium;
    } else if (weight < 650) {
        return QFont::DemiBold;
    } else {
        return QFont::Bold;
    }
#endif
}

class WinioLabel final : public QLabel {
public:
    explicit WinioLabel(QWidget *parent) : QLabel(parent) {
        setScaledContents(true);
    }

    bool elideEnd() const { return m_elide_end; }

    void setElideEnd(bool elide) {
        if (m_elide_end != elide) {
            m_elide_end = elide;
            updateGeometry();
            update();
        }
    }

    void setCustomTextColor(bool has_color, QColor color) {
        m_has_custom_color = has_color;
        m_custom_color = color;
        applyTextColor();
    }

    QSize minimumSizeHint() const override {
        QSize hint = QLabel::minimumSizeHint();
        if (m_elide_end && !wordWrap()) {
            hint.setWidth(0);
        }
        return hint;
    }

protected:
    void paintEvent(QPaintEvent *event) override {
        if (m_elide_end && !wordWrap()) {
#if QT_VERSION >= QT_VERSION_CHECK(6, 0, 0)
            bool has_pixmap = !pixmap().isNull();
#else
            bool has_pixmap = (pixmap() != nullptr && !pixmap()->isNull());
#endif
            if (!has_pixmap) {
                QPainter painter(this);
                QRect rect = contentsRect();
                QString elided = QFontMetrics(font()).elidedText(
                    text(), Qt::ElideRight, std::max(0, rect.width()));
                style()->drawItemText(&painter, rect, alignment(), palette(),
                                      isEnabled(), elided, foregroundRole());
                return;
            }
        }
        QLabel::paintEvent(event);
    }

    void changeEvent(QEvent *event) override {
        QLabel::changeEvent(event);
        if (event->type() == QEvent::PaletteChange && !m_applying_palette) {
            if (m_has_custom_color) {
                applyTextColor();
            }
        }
    }

private:
    void applyTextColor() {
        m_applying_palette = true;
        if (m_has_custom_color) {
            QPalette pal = palette();
            pal.setColor(QPalette::WindowText, m_custom_color);
            setPalette(pal);
        } else {
            setPalette(QPalette());
        }
        m_applying_palette = false;
        update();
    }

    bool m_elide_end = false;
    bool m_has_custom_color = false;
    bool m_applying_palette = false;
    QColor m_custom_color;
};

} // namespace

std::unique_ptr<QLabel> new_label(QWidget *parent) {
    return std::make_unique<WinioLabel>(parent);
}

void label_connect_link_activated(QLabel &w, callback_fn_t<void()> callback,
                                  std::uint8_t const *data) {
    QObject::connect(&w, &QLabel::linkActivated, &w,
                     [callback, data](const QString &href) {
                         if (href.isEmpty()) {
                             callback(data);
                         }
                     });
}

void label_set_image(QLabel &w, QImage const &image) {
    w.setPixmap(QPixmap::fromImage(image));
}

void label_clear_image(QLabel &w) { w.setPixmap(QPixmap()); }

void label_set_font(QLabel &w, rust::Str family, double size,
                    std::uint16_t weight, bool italic) {
    auto font = w.font();
    font.setFamily(QString::fromUtf8(family.data(), family.size()));
    font.setPointSizeF(size);
    font.setWeight(qt_weight_from_numeric(weight));
    font.setItalic(italic);
    w.setFont(font);
}

std::uint16_t font_weight_numeric(QFont const &font) {
    int w = font.weight();
#if QT_VERSION >= QT_VERSION_CHECK(6, 0, 0)
    return static_cast<std::uint16_t>(std::clamp(w, 100, 900));
#else
    if (w <= QFont::Light) {
        return 300;
    } else if (w <= QFont::Normal) {
        return 400;
    } else if (w <= QFont::Medium) {
        return 500;
    } else if (w <= QFont::DemiBold) {
        return 600;
    } else {
        return 700;
    }
#endif
}

bool label_elide_end(QLabel const &w) {
    if (auto const *wl = dynamic_cast<WinioLabel const *>(&w)) {
        return wl->elideEnd();
    }
    return false;
}

void label_set_elide_end(QLabel &w, bool elide) {
    if (auto *wl = dynamic_cast<WinioLabel *>(&w)) {
        wl->setElideEnd(elide);
    }
}

bool label_word_wrap(QLabel const &w) { return w.wordWrap(); }

void label_set_word_wrap(QLabel &w, bool wrap) {
    w.setWordWrap(wrap);
    w.updateGeometry();
    w.update();
}

void label_set_text_color(QLabel &w, bool has_color, std::uint8_t r,
                          std::uint8_t g, std::uint8_t b, std::uint8_t a) {
    if (auto *wl = dynamic_cast<WinioLabel *>(&w)) {
        wl->setCustomTextColor(has_color, QColor(r, g, b, a));
    }
}
