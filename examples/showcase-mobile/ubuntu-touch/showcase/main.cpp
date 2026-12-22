// Qt owns the window and input method; the shared gallery owns its CPU surface.
// This baseline supports committed text only, not marked text or accessibility.
#include <QGuiApplication>
#include <QQuickWindow>
#include <QQuickPaintedItem>
#include <QPainter>
#include <QTimer>
#include <QElapsedTimer>
#include <QInputMethod>
#include <QInputMethodEvent>
#include <QKeyEvent>
#include <QMouseEvent>
#include <QTouchEvent>
#include <QtMath>
#include <algorithm>
#include <cstdint>

extern "C" {
struct Host;
Host *fusuma_lomiri_new();
void fusuma_lomiri_free(Host *);
void fusuma_lomiri_display(Host *, uint32_t, uint32_t, uint32_t);
void fusuma_lomiri_touch(Host *, uint8_t, int32_t, int32_t);
void fusuma_lomiri_text(Host *, const char *);
void fusuma_lomiri_backspace(Host *);
uint8_t fusuma_lomiri_keyboard(Host *);
bool fusuma_lomiri_frame(Host *, uint32_t);
const uint32_t *fusuma_lomiri_pixels(const Host *, uint32_t, uint32_t);
}

class Gallery final : public QQuickPaintedItem {
    Q_OBJECT
public:
    explicit Gallery(QQuickItem *parent = nullptr) : QQuickPaintedItem(parent), host(fusuma_lomiri_new()) {
        setAcceptedMouseButtons(Qt::LeftButton);
        setAcceptTouchEvents(true);
        setFlag(ItemAcceptsInputMethod, true);
        setFocus(true);
        timer.setInterval(33);
        connect(&timer, &QTimer::timeout, this, &Gallery::tick);
        clock.start();
        timer.start();
    }
    ~Gallery() override { timer.stop(); fusuma_lomiri_free(host); }
    void paint(QPainter *painter) override {
        if (!image.isNull()) painter->drawImage(boundingRect(), image);
    }
protected:
    void touchEvent(QTouchEvent *event) override {
        if (event->type() == QEvent::TouchCancel) {
            if (active >= 0) send(4, last);
            active = -1; event->accept(); return;
        }
        for (const auto &point : event->touchPoints()) {
            if (active < 0 && point.state() == Qt::TouchPointPressed) {
                active = point.id(); last = point.pos(); send(0, last);
            } else if (active == point.id()) {
                last = point.pos();
                if (point.state() == Qt::TouchPointMoved) send(1, last);
                if (point.state() == Qt::TouchPointReleased) { send(3, last); active = -1; }
            }
        }
        event->accept();
    }
    void mousePressEvent(QMouseEvent *e) override { if (active < 0) { forceActiveFocus(); send(0, e->localPos()); } e->accept(); }
    void mouseMoveEvent(QMouseEvent *e) override { if (active < 0 && (e->buttons() & Qt::LeftButton)) send(1, e->localPos()); e->accept(); }
    void mouseReleaseEvent(QMouseEvent *e) override { if (active < 0) send(3, e->localPos()); e->accept(); }
    void inputMethodEvent(QInputMethodEvent *e) override {
        // Preedit and replacement ranges are deliberately not passed as committed text.
        if (e->replacementStart() == 0 && e->replacementLength() == 0 && !e->commitString().isEmpty()) {
            const QByteArray text = e->commitString().toUtf8();
            fusuma_lomiri_text(host, text.constData());
        }
        e->accept();
    }
    QVariant inputMethodQuery(Qt::InputMethodQuery query) const override {
        if (query == Qt::ImEnabled) return true;
        return QQuickPaintedItem::inputMethodQuery(query);
    }
    void keyPressEvent(QKeyEvent *e) override {
        if (e->key() == Qt::Key_Backspace) { fusuma_lomiri_backspace(host); e->accept(); return; }
        if (!e->text().isEmpty() && e->text().at(0).isPrint()) {
            const QByteArray text = e->text().toUtf8(); fusuma_lomiri_text(host, text.constData()); e->accept(); return;
        }
        QQuickPaintedItem::keyPressEvent(e);
    }
private:
    void send(uint8_t phase, QPointF point) {
        if (phase == 0) forceActiveFocus();
        const qreal scale = window() ? window()->devicePixelRatio() : 1;
        fusuma_lomiri_touch(host, phase, qRound(point.x() * scale), qRound(point.y() * scale));
    }
    void tick() {
        if (!window() || !window()->isVisible() || width() <= 0 || height() <= 0) { clock.restart(); return; }
        const qreal scale = std::max<qreal>(1, window()->devicePixelRatio());
        const auto w = qRound(width() * scale), h = qRound(height() * scale);
        if (w <= 0 || h <= 0 || w > 65535 || h > 65535) return;
        fusuma_lomiri_display(host, w, h, qRound(scale * 100));
        const auto dt = static_cast<uint32_t>(std::min<qint64>(clock.restart(), 100));
        const auto keyboard = fusuma_lomiri_keyboard(host);
        if (keyboard == 1) { forceActiveFocus(); QGuiApplication::inputMethod()->show(); }
        if (keyboard == 2) QGuiApplication::inputMethod()->hide();
        if (!fusuma_lomiri_frame(host, dt)) return;
        const auto *pixels = fusuma_lomiri_pixels(host, w, h);
        if (!pixels) return;
        // Deep-copy immediately: a subsequent host mutation invalidates the borrowed pixels.
        image = QImage(reinterpret_cast<const uchar *>(pixels), w, h, w * 4, QImage::Format_ARGB32_Premultiplied).copy();
        update();
    }
    Host *host;
    QTimer timer;
    QElapsedTimer clock;
    QImage image;
    int active = -1;
    QPointF last;
};

int main(int argc, char **argv) {
    // QQuickPaintedItem::paint and input/timer mutate one host on the GUI thread.
    qputenv("QSG_RENDER_LOOP", "basic");
    QGuiApplication app(argc, argv);
    QQuickWindow window;
    window.setTitle(QStringLiteral("Fusuma showcase"));
    Gallery gallery(window.contentItem());
    auto resize = [&] { gallery.setSize(window.size()); };
    QObject::connect(&window, &QQuickWindow::widthChanged, resize);
    QObject::connect(&window, &QQuickWindow::heightChanged, resize);
    window.resize(390, 844); resize(); window.show();
    return app.exec();
}
#include "main.moc"
