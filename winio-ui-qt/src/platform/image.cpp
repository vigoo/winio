#include "image.hpp"

std::unique_ptr<QImage> new_image(int width, int height, int stride,
                                  const uchar *bits, QImage::Format format) {
    return std::make_unique<QImage>(bits, width, height, stride, format);
}

std::unique_ptr<QImage> new_image_argb32_premultiplied(int width, int height,
                                                       int stride,
                                                       const uchar *bits) {
    return std::make_unique<QImage>(bits, width, height, stride,
                                    QImage::Format_ARGB32_Premultiplied);
}

std::unique_ptr<QImage> new_image_empty(int width, int height,
                                        QImage::Format format) {
    auto image = std::make_unique<QImage>(width, height, format);
    image->fill(Qt::transparent);
    return image;
}

std::unique_ptr<QImage> new_image_empty_argb32_premultiplied(int width,
                                                             int height) {
    auto image = std::make_unique<QImage>(width, height,
                                          QImage::Format_ARGB32_Premultiplied);
    image->fill(Qt::transparent);
    return image;
}

std::unique_ptr<QImage> image_copy(const QImage &image) {
    return std::make_unique<QImage>(image.copy());
}

std::unique_ptr<QImage> image_to_rgba8(const QImage &image) {
    return std::make_unique<QImage>(
        image.convertToFormat(QImage::Format_RGBA8888));
}

std::size_t image_bytes_per_line(const QImage &image) {
    return image.bytesPerLine();
}

rust::Slice<const uint8_t> image_bytes(const QImage &image) {
    const auto *bits = reinterpret_cast<const uint8_t *>(image.constBits());
    const auto len = static_cast<size_t>(image.sizeInBytes());
    if (!bits || len == 0) {
        return rust::Slice<const uint8_t>();
    }
    return rust::Slice<const uint8_t>(bits, len);
}
