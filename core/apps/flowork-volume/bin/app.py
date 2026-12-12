#!/usr/bin/env python3
"""Glass-style playback, recording, and device controls for Flowork OS."""

import argparse
import sys
from pathlib import Path

from PyQt6.QtCore import QSize, Qt, QTimer
from PyQt6.QtGui import QIcon, QImage, QKeySequence, QPainter, QPixmap, QShortcut
from PyQt6.QtWidgets import (
    QApplication,
    QComboBox,
    QFrame,
    QHBoxLayout,
    QLabel,
    QPushButton,
    QScrollArea,
    QSlider,
    QTabWidget,
    QVBoxLayout,
    QWidget,
)

from audio import AudioController, AudioError, AudioState, volume_percent


APP_BACKGROUND = Path("/opt/floworkos/assets/flowork-glass-background.png")
WINDOW_SIZE = QSize(1066, 662)
REFRESH_INTERVAL_MS = 3000


STYLE = """
QWidget#rootWindow {
    color: #263846;
    background: qlineargradient(x1: 0, y1: 0, x2: 1, y2: 1,
        stop: 0 rgba(229, 241, 246, 0.98),
        stop: 1 rgba(189, 213, 224, 0.98));
    font-family: "Inter", "Segoe UI", sans-serif;
}
QFrame#headerPanel, QFrame#heroCard, QFrame#audioCard, QFrame#emptyCard {
    background-color: rgba(238, 247, 250, 0.64);
    border: 1px solid rgba(255, 255, 255, 0.78);
    border-radius: 14px;
}
QFrame#heroCard {
    background-color: rgba(220, 239, 244, 0.70);
}
QFrame#emptyCard {
    background-color: rgba(238, 247, 250, 0.38);
    border-style: dashed;
}
QLabel#appTitle {
    color: #253947;
    font-size: 20px;
    font-weight: 700;
}
QLabel#sectionTitle {
    color: #2a404e;
    font-size: 14px;
    font-weight: 700;
}
QLabel#audioName {
    color: #293d4b;
    font-size: 13px;
    font-weight: 650;
}
QLabel#mutedText, QLabel#footerText {
    color: #5a6e7c;
    font-size: 11px;
}
QLabel#statusBadge, QLabel#onlineBadge, QLabel#errorBadge {
    color: #31574f;
    background-color: rgba(208, 233, 225, 0.68);
    border: 1px solid rgba(174, 211, 199, 0.82);
    border-radius: 9px;
    padding: 5px 9px;
    font-size: 10px;
    font-weight: 700;
}
QLabel#errorBadge {
    color: #704b42;
    background-color: rgba(248, 225, 218, 0.78);
    border-color: rgba(231, 189, 174, 0.88);
}
QTabWidget::pane {
    background: transparent;
    border: none;
    top: -1px;
}
QTabBar::tab {
    color: #425968;
    background-color: rgba(239, 247, 250, 0.42);
    border: 1px solid rgba(255, 255, 255, 0.62);
    border-bottom: none;
    border-top-left-radius: 9px;
    border-top-right-radius: 9px;
    padding: 8px 14px;
    margin-right: 4px;
    font-size: 11px;
    font-weight: 600;
}
QTabBar::tab:selected {
    color: #294453;
    background-color: rgba(238, 247, 250, 0.78);
    border-color: rgba(255, 255, 255, 0.86);
}
QTabBar::tab:hover:!selected {
    background-color: rgba(255, 255, 255, 0.64);
}
QScrollArea {
    background: transparent;
    border: none;
}
QScrollArea::viewport, QWidget#pageContent {
    background: transparent;
}
QPushButton {
    color: #2c4351;
    background-color: rgba(243, 249, 251, 0.48);
    border: 1px solid rgba(255, 255, 255, 0.78);
    border-radius: 9px;
    min-height: 29px;
    padding: 0 10px;
    font-size: 11px;
    font-weight: 600;
}
QPushButton:hover {
    background-color: rgba(255, 255, 255, 0.78);
    border-color: rgba(127, 165, 181, 0.58);
}
QPushButton:pressed {
    background-color: rgba(205, 226, 234, 0.84);
}
QPushButton#primaryButton {
    color: #294453;
    background-color: rgba(211, 231, 238, 0.76);
    border-color: rgba(255, 255, 255, 0.92);
}
QPushButton#imageWindowControl {
    background: transparent;
    border: none;
    min-width: 0;
    min-height: 0;
    padding: 0;
}
QPushButton#imageWindowControl:hover {
    background: transparent;
    border: none;
}
QComboBox {
    color: #293e4c;
    background-color: rgba(247, 251, 252, 0.72);
    border: 1px solid rgba(255, 255, 255, 0.86);
    border-radius: 8px;
    min-height: 28px;
    padding: 2px 8px;
    font-size: 11px;
}
QComboBox::drop-down {
    border: none;
    width: 22px;
}
QComboBox QAbstractItemView {
    color: #293e4c;
    background-color: rgba(239, 247, 250, 0.98);
    selection-background-color: rgba(193, 221, 231, 0.84);
    border: 1px solid rgba(255, 255, 255, 0.92);
    outline: none;
}
QSlider::groove:horizontal {
    height: 6px;
    background: rgba(91, 119, 134, 0.22);
    border-radius: 3px;
}
QSlider::sub-page:horizontal {
    background: rgba(91, 164, 183, 0.78);
    border-radius: 3px;
}
QSlider::handle:horizontal {
    width: 15px;
    margin: -5px 0;
    background: rgba(250, 253, 254, 0.98);
    border: 1px solid rgba(115, 156, 172, 0.76);
    border-radius: 8px;
}
QScrollBar:vertical {
    background: rgba(91, 119, 134, 0.16);
    width: 10px;
    margin: 3px 2px;
    border-radius: 5px;
}
QScrollBar::handle:vertical {
    background: rgba(79, 129, 149, 0.66);
    border: 1px solid rgba(255, 255, 255, 0.64);
    border-radius: 5px;
    min-height: 30px;
}
QScrollBar::handle:vertical:hover {
    background: rgba(66, 122, 145, 0.84);
}
QScrollBar::add-line:vertical, QScrollBar::sub-line:vertical {
    height: 0;
}
QScrollBar::add-page:vertical, QScrollBar::sub-page:vertical {
    background: transparent;
}
"""


class AudioWindow(QWidget):
    def __init__(self):
        super().__init__(
            None,
            Qt.WindowType.Dialog | Qt.WindowType.FramelessWindowHint,
        )
        self.controller = AudioController()
        self.background = QPixmap(str(APP_BACKGROUND))
        if self.background.isNull():
            raise OSError(f"Could not load the required background: {APP_BACKGROUND}")
        self.background_image = self.background.toImage()
        self.background_frame = self.background_image.scaled(
            WINDOW_SIZE,
            Qt.AspectRatioMode.IgnoreAspectRatio,
            Qt.TransformationMode.SmoothTransformation,
        )
        self.page_layouts: dict[str, QVBoxLayout] = {}
        self.dragging = False
        self.last_error: AudioError | None = None

        self.setObjectName("rootWindow")
        self.setAttribute(Qt.WidgetAttribute.WA_TranslucentBackground, True)
        self.setAttribute(Qt.WidgetAttribute.WA_NoSystemBackground, True)
        self.setAutoFillBackground(False)
        self.setWindowTitle("Flowork Volume")
        self.setWindowIcon(QIcon.fromTheme("audio-volume-high"))
        self.setFixedSize(WINDOW_SIZE)
        self.setStyleSheet(STYLE)

        self._build_ui()
        self._build_image_window_control()
        self.refresh()
        QShortcut(QKeySequence("Escape"), self).activated.connect(self.close)

        self.refresh_timer = QTimer(self)
        self.refresh_timer.setInterval(REFRESH_INTERVAL_MS)
        self.refresh_timer.timeout.connect(self.refresh)
        self.refresh_timer.start()

    def paintEvent(self, event):
        painter = QPainter(self)
        painter.drawImage(self.rect(), self.background_frame)

    def resizeEvent(self, event):
        self.background_frame = self.background_image.scaled(
            event.size(),
            Qt.AspectRatioMode.IgnoreAspectRatio,
            Qt.TransformationMode.SmoothTransformation,
        )
        if hasattr(self, "image_window_control"):
            self._position_image_window_control()
        super().resizeEvent(event)

    def _build_image_window_control(self):
        self.image_window_control = QPushButton(self)
        self.image_window_control.setObjectName("imageWindowControl")
        self.image_window_control.setAccessibleName("Close Flowork Volume")
        self.image_window_control.setStyleSheet(
            "QPushButton#imageWindowControl { background: transparent; border: none; }"
        )
        self.image_window_control.clicked.connect(self.close)
        self._position_image_window_control()

    def _position_image_window_control(self):
        center_x = round(53 * self.width() / self.background.width())
        center_y = round(48 * self.height() / self.background.height())
        self.image_window_control.setGeometry(center_x - 11, center_y - 11, 22, 22)
        self.image_window_control.raise_()

    def _build_ui(self):
        layout = QVBoxLayout(self)
        layout.setContentsMargins(130, 88, 130, 78)
        layout.setSpacing(8)

        header = QFrame()
        header.setObjectName("headerPanel")
        header_layout = QHBoxLayout(header)
        header_layout.setContentsMargins(12, 4, 12, 4)
        header_layout.setSpacing(10)

        self.refresh_button = self._button(
            "↻", self.refresh, "Refresh audio devices and streams"
        )
        self.refresh_button.setFixedWidth(38)
        header_layout.addWidget(self.refresh_button)

        title = QLabel("Volume Control")
        title.setObjectName("appTitle")
        title.setAlignment(Qt.AlignmentFlag.AlignCenter)
        header_layout.addWidget(title, 1)

        self.status_badge = QLabel("Checking audio")
        self.status_badge.setObjectName("statusBadge")
        self.status_badge.setAlignment(Qt.AlignmentFlag.AlignCenter)
        header_layout.addWidget(self.status_badge)
        layout.addWidget(header)

        hero = QFrame()
        hero.setObjectName("heroCard")
        hero_layout = QHBoxLayout(hero)
        hero_layout.setContentsMargins(14, 8, 14, 8)
        hero_layout.setSpacing(10)

        icon = QLabel("♫")
        icon.setStyleSheet("color: #527d8d; font-size: 24px; font-weight: 700;")
        icon.setFixedWidth(32)
        icon.setAlignment(Qt.AlignmentFlag.AlignCenter)
        hero_layout.addWidget(icon)

        hero_text = QVBoxLayout()
        hero_text.setSpacing(1)
        self.hero_title = QLabel("Playback and recording")
        self.hero_title.setObjectName("sectionTitle")
        self.hero_detail = QLabel("Manage device levels and active audio streams")
        self.hero_detail.setObjectName("mutedText")
        hero_text.addWidget(self.hero_title)
        hero_text.addWidget(self.hero_detail)
        hero_layout.addLayout(hero_text, 1)
        layout.addWidget(hero)

        self.tabs = QTabWidget()
        self.tabs.setDocumentMode(True)
        for key, title in (
            ("playback", "Playback"),
            ("recording", "Recording"),
            ("outputs", "Output Devices"),
            ("inputs", "Input Devices"),
        ):
            self._add_page(key, title)
        layout.addWidget(self.tabs, 1)

        footer = QHBoxLayout()
        footer.setContentsMargins(2, 0, 2, 0)
        self.footer_status = QLabel("Changes apply to active devices and streams")
        self.footer_status.setObjectName("footerText")
        footer.addWidget(self.footer_status, 1)
        layout.addLayout(footer)

    def _add_page(self, key: str, title: str):
        page = QWidget()
        page_layout = QVBoxLayout(page)
        page_layout.setContentsMargins(0, 0, 0, 0)
        scroll = QScrollArea()
        scroll.setObjectName(f"{key}ScrollArea")
        scroll.setWidgetResizable(True)
        scroll.setVerticalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOn)
        scroll.setHorizontalScrollBarPolicy(Qt.ScrollBarPolicy.ScrollBarAlwaysOff)
        scroll.viewport().setAttribute(Qt.WidgetAttribute.WA_TranslucentBackground, True)
        scroll.viewport().setAutoFillBackground(False)

        content = QWidget()
        content.setObjectName("pageContent")
        content.setAttribute(Qt.WidgetAttribute.WA_TranslucentBackground, True)
        content.setAutoFillBackground(False)
        content_layout = QVBoxLayout(content)
        content_layout.setContentsMargins(2, 2, 2, 2)
        content_layout.setSpacing(7)
        scroll.setWidget(content)
        page_layout.addWidget(scroll)
        self.page_layouts[key] = content_layout
        self.tabs.addTab(page, title)

    @staticmethod
    def _card() -> QFrame:
        card = QFrame()
        card.setObjectName("audioCard")
        return card

    @staticmethod
    def _button(text: str, callback, tooltip: str) -> QPushButton:
        button = QPushButton(text)
        button.setToolTip(tooltip)
        button.setCursor(Qt.CursorShape.PointingHandCursor)
        button.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        button.clicked.connect(callback)
        return button

    def _clear_page(self, key: str):
        layout = self.page_layouts[key]
        while layout.count():
            item = layout.takeAt(0)
            widget = item.widget()
            if widget is not None:
                widget.deleteLater()

    def _add_empty_state(self, key: str, message: str):
        card = QFrame()
        card.setObjectName("emptyCard")
        card_layout = QVBoxLayout(card)
        card_layout.setContentsMargins(14, 14, 14, 14)
        label = QLabel(message)
        label.setObjectName("mutedText")
        label.setAlignment(Qt.AlignmentFlag.AlignCenter)
        card_layout.addWidget(label)
        self.page_layouts[key].addWidget(card)
        self.page_layouts[key].addStretch(1)

    def refresh(self):
        if self.dragging:
            return
        try:
            state = self.controller.snapshot()
        except AudioError as error:
            self.last_error = error
            self.status_badge.setText("AUDIO UNAVAILABLE")
            self.status_badge.setToolTip(str(error))
            self.status_badge.setObjectName("errorBadge")
            self._polish_status_badge()
            self.hero_title.setText("Audio service unavailable")
            self.hero_detail.setText(str(error))
            self.footer_status.setText("Check the PipeWire / PulseAudio service")
            for key in self.page_layouts:
                self._clear_page(key)
                self._add_empty_state(key, str(error))
            return

        self.last_error = None
        self.status_badge.setText("AUDIO READY")
        self.status_badge.setToolTip("")
        self.status_badge.setObjectName("statusBadge")
        self._polish_status_badge()
        backend = "PipeWire" if any(
            device.get("driver") == "PipeWire" for device in state.sinks
        ) else "PulseAudio"
        self.hero_title.setText(
            f"{len(state.sinks)} output devices · {len(state.sources)} input devices"
        )
        self.hero_detail.setText(f"{backend} audio · levels refresh automatically")
        self.footer_status.setText(f"Managed by {backend} · PulseAudio compatible")
        self._refresh_playback(state)
        self._refresh_recording(state)
        self._refresh_devices("outputs", "output", state.sinks, state.default_sink)
        self._refresh_devices("inputs", "input", state.sources, state.default_source)

    def _polish_status_badge(self):
        self.status_badge.style().unpolish(self.status_badge)
        self.status_badge.style().polish(self.status_badge)

    def _refresh_playback(self, state: AudioState):
        self._clear_page("playback")
        layout = self.page_layouts["playback"]
        self._add_section_header(layout, "Apps playing audio", len(state.playback_streams))
        device_names = {item.get("index"): item for item in state.sinks}
        for stream in state.playback_streams:
            self._add_stream_card("playback", stream, state.sinks, device_names)
        if not state.playback_streams:
            self._add_empty_state("playback", "No active playback streams")
        else:
            layout.addStretch(1)

    def _refresh_recording(self, state: AudioState):
        self._clear_page("recording")
        layout = self.page_layouts["recording"]
        self._add_section_header(
            layout, "Apps recording audio", len(state.recording_streams)
        )
        device_names = {item.get("index"): item for item in state.sources}
        for stream in state.recording_streams:
            self._add_stream_card("recording", stream, state.sources, device_names)
        if not state.recording_streams:
            self._add_empty_state("recording", "No active recording streams")
        else:
            layout.addStretch(1)

    def _refresh_devices(
        self,
        page_key: str,
        direction: str,
        devices: list[dict],
        default_name: str,
    ):
        self._clear_page(page_key)
        layout = self.page_layouts[page_key]
        self._add_section_header(
            layout,
            "Output devices" if direction == "output" else "Input devices",
            len(devices),
        )
        for device in devices:
            self._add_device_card(direction, device, device.get("name") == default_name)
        if not devices:
            self._add_empty_state(page_key, "No audio devices are available")
        else:
            layout.addStretch(1)

    def _add_section_header(self, layout: QVBoxLayout, title: str, count: int):
        row = QHBoxLayout()
        label = QLabel(title)
        label.setObjectName("sectionTitle")
        total = QLabel(str(count))
        total.setObjectName("mutedText")
        row.addWidget(label)
        row.addStretch(1)
        row.addWidget(total)
        layout.addLayout(row)

    def _add_device_card(self, direction: str, device: dict, is_default: bool):
        name = str(device.get("name", ""))
        card = self._card()
        layout = QVBoxLayout(card)
        layout.setContentsMargins(12, 8, 12, 8)
        layout.setSpacing(5)

        top = QHBoxLayout()
        labels = QVBoxLayout()
        labels.setSpacing(1)
        title = QLabel(str(device.get("description") or name or "Audio device"))
        title.setObjectName("audioName")
        title.setTextInteractionFlags(Qt.TextInteractionFlag.TextSelectableByMouse)
        subtitle = QLabel(name)
        subtitle.setObjectName("mutedText")
        subtitle.setTextInteractionFlags(Qt.TextInteractionFlag.TextSelectableByMouse)
        labels.addWidget(title)
        labels.addWidget(subtitle)
        top.addLayout(labels, 1)
        if is_default:
            badge = QLabel("DEFAULT")
            badge.setObjectName("onlineBadge")
            top.addWidget(badge, alignment=Qt.AlignmentFlag.AlignVCenter)
        else:
            top.addWidget(
                self._button(
                    "Set default",
                    lambda _checked=False, d=direction, n=name: self._apply(
                        lambda: self.controller.set_default_device(d, n)
                    ),
                    "Use this as the default audio device",
                )
            )
        layout.addLayout(top)
        self._add_volume_row(
            layout,
            device,
            lambda value, d=direction, n=name: self._apply(
                lambda: self.controller.set_device_volume(d, n, value)
            ),
            lambda muted, d=direction, n=name: self._apply(
                lambda: self.controller.set_device_mute(d, n, muted)
            ),
            direction,
        )
        self._add_port_selector(layout, direction, device)
        self.page_layouts["outputs" if direction == "output" else "inputs"].addWidget(card)

    def _add_stream_card(
        self,
        direction: str,
        stream: dict,
        devices: list[dict],
        devices_by_index: dict,
    ):
        index = stream.get("index")
        properties = stream.get("properties")
        properties = properties if isinstance(properties, dict) else {}
        title_text = (
            properties.get("application.name")
            or properties.get("media.name")
            or properties.get("node.name")
            or f"Audio stream {index}"
        )
        detail_text = properties.get("media.name") or properties.get("media.role") or ""

        card = self._card()
        layout = QVBoxLayout(card)
        layout.setContentsMargins(12, 8, 12, 8)
        layout.setSpacing(5)
        top = QHBoxLayout()
        labels = QVBoxLayout()
        labels.setSpacing(1)
        title = QLabel(str(title_text))
        title.setObjectName("audioName")
        detail = QLabel(str(detail_text))
        detail.setObjectName("mutedText")
        labels.addWidget(title)
        if detail_text and detail_text != title_text:
            labels.addWidget(detail)
        top.addLayout(labels, 1)
        layout.addLayout(top)

        current_device_index = stream.get(
            "sink" if direction == "playback" else "source"
        )
        current_device = devices_by_index.get(current_device_index, {})
        current_device_name = str(current_device.get("description") or "Audio device")
        route = QComboBox()
        route.setAccessibleName(
            "Playback output device" if direction == "playback" else "Recording input device"
        )
        for device in devices:
            route.addItem(
                str(device.get("description") or device.get("name") or "Audio device"),
                device.get("name"),
            )
        current_name = current_device.get("name")
        if current_name:
            route.setCurrentIndex(max(0, route.findData(current_name)))
        if not devices:
            route.setEnabled(False)
        route.currentIndexChanged.connect(
            lambda position, d=direction, i=index, combo=route: self._move_stream(
                d, i, combo.itemData(position)
            )
        )
        layout.addWidget(route)

        if index is None:
            layout.addWidget(self._muted_label("Stream identifier is unavailable"))
        else:
            self._add_volume_row(
                layout,
                stream,
                lambda value, d=direction, i=index: self._apply(
                    lambda: self.controller.set_stream_volume(d, i, value)
                ),
                lambda muted, d=direction, i=index: self._apply(
                    lambda: self.controller.set_stream_mute(d, i, muted)
                ),
                current_device_name,
            )
        self.page_layouts[
            "playback" if direction == "playback" else "recording"
        ].addWidget(card)

    def _add_volume_row(
        self,
        parent_layout: QVBoxLayout,
        item: dict,
        set_volume,
        set_mute,
        accessible_name: str,
    ):
        row = QHBoxLayout()
        row.setSpacing(9)
        slider = QSlider(Qt.Orientation.Horizontal)
        slider.setRange(0, 150)
        current_volume = volume_percent(item)
        slider.setValue(min(150, current_volume))
        slider.setAccessibleName(f"{accessible_name} volume")
        slider.setToolTip(f"{current_volume}%")
        value_label = QLabel(f"{current_volume}%")
        value_label.setObjectName("mutedText")
        value_label.setFixedWidth(42)
        value_label.setAlignment(Qt.AlignmentFlag.AlignRight | Qt.AlignmentFlag.AlignVCenter)
        muted = bool(item.get("mute", False))
        mute_button = self._button(
            "Unmute" if muted else "Mute",
            lambda _checked=False, value=not muted: set_mute(value),
            "Unmute audio" if muted else "Mute audio",
        )
        mute_button.setFixedWidth(68)
        slider.valueChanged.connect(
            lambda value, label=value_label, control=slider: (
                label.setText(f"{value}%"),
                control.setToolTip(f"{value}%"),
            )
        )
        slider.sliderPressed.connect(self._begin_drag)
        slider.sliderReleased.connect(
            lambda control=slider, callback=set_volume: self._finish_drag(
                callback, control.value()
            )
        )
        row.addWidget(slider, 1)
        row.addWidget(value_label)
        row.addWidget(mute_button)
        parent_layout.addLayout(row)

    def _add_port_selector(self, layout: QVBoxLayout, direction: str, device: dict):
        ports = device.get("ports")
        if not isinstance(ports, list) or not ports:
            return
        name = str(device.get("name", ""))
        selector = QComboBox()
        selector.setAccessibleName("Output port" if direction == "output" else "Input port")
        for port in ports:
            if not isinstance(port, dict) or not port.get("name"):
                continue
            label = str(port.get("description") or port["name"])
            if port.get("availability") == "not available":
                label += " · unavailable"
            selector.addItem(label, port["name"])
        current_port = device.get("active_port")
        if current_port:
            selector.setCurrentIndex(max(0, selector.findData(current_port)))
        selector.setEnabled(selector.count() > 0)
        selector.currentIndexChanged.connect(
            lambda position, d=direction, n=name, combo=selector: self._apply(
                lambda: self.controller.set_device_port(
                    d, n, combo.itemData(position)
                )
            )
            if position >= 0
            else None
        )
        layout.addWidget(selector)

    def _move_stream(self, direction: str, index: int, device_name: str | None):
        if index is None or not device_name:
            return
        self._apply(lambda: self.controller.move_stream(direction, index, device_name))

    def _begin_drag(self):
        self.dragging = True

    def _finish_drag(self, callback, value: int):
        self.dragging = False
        self._apply(lambda: callback(value))

    def _apply(self, action):
        try:
            action()
        except AudioError as error:
            self.last_error = error
            self.status_badge.setText("AUDIO ACTION FAILED")
            self.status_badge.setToolTip(str(error))
            self.status_badge.setObjectName("errorBadge")
            self._polish_status_badge()
            return
        self.refresh()

    @staticmethod
    def _muted_label(text: str) -> QLabel:
        label = QLabel(text)
        label.setObjectName("mutedText")
        return label

def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Flowork Volume")
    parser.add_argument(
        "--check-health",
        action="store_true",
        help="Create the UI and exit without opening a desktop window",
    )
    args = parser.parse_args(argv)
    if not APP_BACKGROUND.is_file():
        print(
            f"Flowork Volume: required glass background not found: {APP_BACKGROUND}",
            file=sys.stderr,
        )
        return 2

    app = QApplication(sys.argv[:1])
    app.setApplicationName("flowork-volume")
    app.setApplicationDisplayName("Flowork Volume")
    app.setDesktopFileName("flowork-volume")
    app.setWindowIcon(QIcon.fromTheme("audio-volume-high"))
    try:
        window = AudioWindow()
    except OSError as error:
        print(f"Flowork Volume: {error}", file=sys.stderr)
        return 2

    if args.check_health:
        app.processEvents()
        if window.last_error is not None:
            print(f"Flowork Volume: {window.last_error}", file=sys.stderr)
            window.close()
            return 2
        window.close()
        print("HEALTH_OK: Flowork Volume initialized.")
        return 0

    screen = app.primaryScreen()
    if screen is not None:
        window.move(screen.availableGeometry().center() - window.rect().center())
    window.show()
    return app.exec()


if __name__ == "__main__":
    raise SystemExit(main())
