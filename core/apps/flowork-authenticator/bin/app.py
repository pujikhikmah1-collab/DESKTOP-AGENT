#!/usr/bin/env python3
"""Flowork Authenticator: local encrypted TOTP codes."""

import argparse
import sys
import time
from pathlib import Path

from PyQt6.QtCore import QEvent, Qt, QTimer
from PyQt6.QtGui import QFont
from PyQt6.QtWidgets import (
    QApplication,
    QCheckBox,
    QDialog,
    QDialogButtonBox,
    QFormLayout,
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QMainWindow,
    QMessageBox,
    QProgressBar,
    QPushButton,
    QScrollArea,
    QSizePolicy,
    QVBoxLayout,
    QWidget,
)

from totp import generate_totp, make_account, parse_otpauth_uri
from vault import Vault, VaultError, default_vault_path


IDLE_LOCK_SECONDS = 5 * 60
CLIPBOARD_CLEAR_SECONDS = 20

STYLESHEET = """
QMainWindow, QWidget#root {
    background: #080d17;
    color: #e7edf7;
    font-family: "Inter", "Segoe UI", sans-serif;
    font-size: 13px;
}
QWidget#panel {
    background: #101a2a;
    border: 1px solid #263650;
    border-radius: 18px;
}
QWidget#accountCard {
    background: #111d30;
    border: 1px solid #263650;
    border-radius: 16px;
}
QLabel#eyebrow {
    color: #63e6be;
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 1.5px;
}
QLabel#title {
    color: #f2f6ff;
    font-size: 28px;
    font-weight: 700;
}
QLabel#subtitle, QLabel#muted {
    color: #9cacc4;
}
QLabel#accountTitle {
    color: #eaf0fb;
    font-size: 15px;
    font-weight: 650;
}
QLabel#code {
    color: #79f2cb;
    font-family: "JetBrains Mono", "DejaVu Sans Mono", monospace;
    font-size: 29px;
    font-weight: 700;
    letter-spacing: 3px;
}
QLabel#timer {
    color: #a9bad2;
    font-family: "JetBrains Mono", monospace;
    font-size: 12px;
}
QLineEdit {
    background: #0a1220;
    color: #edf3fd;
    border: 1px solid #30435f;
    border-radius: 9px;
    padding: 11px 12px;
    selection-background-color: #16a77d;
}
QLineEdit:focus {
    border: 1px solid #63e6be;
}
QPushButton {
    background: #182942;
    color: #eaf0fb;
    border: 1px solid #354c6d;
    border-radius: 10px;
    padding: 10px 15px;
    font-weight: 600;
}
QPushButton:hover {
    background: #213854;
    border-color: #63e6be;
}
QPushButton#primary {
    background: #63e6be;
    color: #06120f;
    border: none;
    font-weight: 750;
}
QPushButton#primary:hover {
    background: #8af3d2;
}
QPushButton#danger {
    color: #ff9a9a;
    border-color: #58313b;
}
QPushButton#danger:hover {
    background: #3a202a;
    border-color: #ff8181;
}
QProgressBar {
    background: #1d2b41;
    border: 0;
    border-radius: 3px;
    max-height: 5px;
    text-align: center;
}
QProgressBar::chunk {
    background: #63e6be;
    border-radius: 3px;
}
QScrollArea {
    background: transparent;
    border: none;
}
QScrollArea > QWidget > QWidget {
    background: transparent;
}
QCheckBox {
    color: #a9bad2;
    spacing: 8px;
}
"""


class AddAccountDialog(QDialog):
    def __init__(self, parent=None):
        super().__init__(parent)
        self.setWindowTitle("Add authenticator account")
        self.setMinimumWidth(480)
        self.setStyleSheet(STYLESHEET)
        self._account = None

        layout = QVBoxLayout(self)
        layout.setContentsMargins(24, 22, 24, 20)
        layout.setSpacing(14)

        heading = QLabel("Add an account")
        heading.setObjectName("accountTitle")
        layout.addWidget(heading)
        hint = QLabel(
            "Paste an otpauth://totp URI, or enter the setup key shown by the service."
        )
        hint.setObjectName("muted")
        hint.setWordWrap(True)
        layout.addWidget(hint)

        form = QFormLayout()
        form.setVerticalSpacing(12)
        self.issuer = QLineEdit()
        self.issuer.setPlaceholderText("Google")
        self.issuer.setMaxLength(100)
        self.account = QLineEdit()
        self.account.setPlaceholderText("name@example.com")
        self.account.setMaxLength(254)
        self.secret = QLineEdit()
        self.secret.setPlaceholderText("Base32 setup key or otpauth:// URI")
        self.secret.setEchoMode(QLineEdit.EchoMode.Password)
        self.secret.setMaxLength(4096)
        form.addRow("Issuer", self.issuer)
        form.addRow("Account", self.account)
        form.addRow("Setup key / URI", self.secret)
        layout.addLayout(form)

        show_secret = QCheckBox("Show setup key while entering")
        show_secret.toggled.connect(
            lambda visible: self.secret.setEchoMode(
                QLineEdit.EchoMode.Normal if visible else QLineEdit.EchoMode.Password
            )
        )
        layout.addWidget(show_secret)

        buttons = QDialogButtonBox(
            QDialogButtonBox.StandardButton.Cancel
            | QDialogButtonBox.StandardButton.Save
        )
        buttons.accepted.connect(self._validate_and_accept)
        buttons.rejected.connect(self.reject)
        save_button = buttons.button(QDialogButtonBox.StandardButton.Save)
        save_button.setObjectName("primary")
        layout.addWidget(buttons)

    def account_data(self):
        return dict(self._account) if self._account else None

    def _validate_and_accept(self):
        value = self.secret.text().strip()
        try:
            if value.lower().startswith("otpauth://"):
                self._account = parse_otpauth_uri(value)
            else:
                self._account = make_account(
                    self.issuer.text() or "Google",
                    self.account.text(),
                    value,
                )
        except ValueError as exc:
            QMessageBox.warning(self, "Check account details", str(exc))
            return

        self.secret.clear()
        self.accept()


class AccountCard(QWidget):
    def __init__(self, account, copy_callback, delete_callback, parent=None):
        super().__init__(parent)
        self.account = account
        self.copy_callback = copy_callback
        self.delete_callback = delete_callback
        self._last_period = None
        self.setObjectName("accountCard")
        self.setSizePolicy(QSizePolicy.Policy.Expanding, QSizePolicy.Policy.Fixed)

        layout = QVBoxLayout(self)
        layout.setContentsMargins(20, 16, 20, 15)
        layout.setSpacing(9)

        header = QHBoxLayout()
        names = QVBoxLayout()
        title = QLabel(account["issuer"])
        title.setObjectName("accountTitle")
        subtitle = QLabel(account["account"])
        subtitle.setObjectName("muted")
        names.addWidget(title)
        names.addWidget(subtitle)
        header.addLayout(names, 1)

        self.copy_button = QPushButton("Copy code")
        self.copy_button.clicked.connect(self._copy)
        header.addWidget(self.copy_button)
        delete_button = QPushButton("Remove")
        delete_button.setObjectName("danger")
        delete_button.clicked.connect(self._remove)
        header.addWidget(delete_button)
        layout.addLayout(header)

        code_row = QHBoxLayout()
        self.code_label = QLabel("------")
        self.code_label.setObjectName("code")
        self.code_label.setTextInteractionFlags(Qt.TextInteractionFlag.NoTextInteraction)
        self.timer_label = QLabel("")
        self.timer_label.setObjectName("timer")
        code_row.addWidget(self.code_label)
        code_row.addStretch(1)
        code_row.addWidget(self.timer_label)
        layout.addLayout(code_row)

        self.progress = QProgressBar()
        self.progress.setTextVisible(False)
        layout.addWidget(self.progress)
        self.refresh(time.time())

    def refresh(self, now):
        period = self.account["period"]
        elapsed = now % period
        remaining = max(1, period - int(elapsed))
        period_index = int(now // period)
        if period_index != self._last_period:
            self.code_label.setText(
                generate_totp(
                    self.account["secret"],
                    timestamp=now,
                    algorithm=self.account["algorithm"],
                    digits=self.account["digits"],
                    period=period,
                )
            )
            self._last_period = period_index
        self.timer_label.setText(f"{remaining:02d}s")
        self.progress.setMaximum(period)
        self.progress.setValue(remaining)

    def _copy(self):
        self.copy_callback(self.code_label.text())

    def _remove(self):
        self.delete_callback(self.account)

    def clear_code(self):
        self.code_label.setText("------")
        self.account["secret"] = ""


class AuthenticatorWindow(QMainWindow):
    def __init__(self, vault_path: Path | None = None):
        super().__init__()
        self.vault_path = Path(vault_path) if vault_path else default_vault_path()
        self.vault = None
        self.cards = []
        self._last_activity = time.monotonic()
        self._clipboard_code = None
        self._clipboard_timer = QTimer(self)
        self._clipboard_timer.setSingleShot(True)
        self._clipboard_timer.timeout.connect(self._clear_clipboard)
        self._tick_timer = QTimer(self)
        self._tick_timer.timeout.connect(self._tick)
        self._idle_timer = QTimer(self)
        self._idle_timer.timeout.connect(self._check_idle_lock)

        self.setWindowTitle("Flowork Authenticator")
        self.setMinimumSize(720, 580)
        self.resize(880, 680)
        self.setStyleSheet(STYLESHEET)
        self._show_locked()

        app = QApplication.instance()
        app.installEventFilter(self)
        self._idle_timer.start(15_000)

    def eventFilter(self, watched, event):
        if event.type() in {
            QEvent.Type.MouseButtonPress,
            QEvent.Type.KeyPress,
            QEvent.Type.Wheel,
        }:
            self._last_activity = time.monotonic()
        return super().eventFilter(watched, event)

    def closeEvent(self, event):
        self._clear_clipboard()
        self._lock_vault()
        event.accept()

    def _show_locked(self, error_message=None):
        self._clear_account_cards()
        self._lock_vault()

        root = QWidget()
        root.setObjectName("root")
        layout = QVBoxLayout(root)
        layout.setContentsMargins(42, 34, 42, 36)

        heading = QLabel("FLOWORK  /  PRIVATE UTILITIES")
        heading.setObjectName("eyebrow")
        layout.addWidget(heading)
        layout.addSpacing(15)

        panel = QWidget()
        panel.setObjectName("panel")
        panel_layout = QVBoxLayout(panel)
        panel_layout.setContentsMargins(30, 28, 30, 28)
        panel_layout.setSpacing(14)
        title = QLabel("Your codes, under your control.")
        title.setObjectName("title")
        title.setWordWrap(True)
        panel_layout.addWidget(title)

        if self.vault_path.exists() or self.vault_path.is_symlink():
            description = (
                "Unlock your local vault. Your setup keys are encrypted on this device "
                "and are never sent to a server."
            )
            button_text = "Unlock vault"
            action = self._unlock
            placeholder = "Master password"
        else:
            description = (
                "Create a master password to protect your authenticator accounts. "
                "It cannot be recovered if you forget it."
            )
            button_text = "Create encrypted vault"
            action = self._create_vault
            placeholder = "New master password (12+ characters)"

        subtitle = QLabel(description)
        subtitle.setObjectName("subtitle")
        subtitle.setWordWrap(True)
        panel_layout.addWidget(subtitle)

        self.password_input = QLineEdit()
        self.password_input.setEchoMode(QLineEdit.EchoMode.Password)
        self.password_input.setPlaceholderText(placeholder)
        self.password_input.setMaxLength(1024)
        self.password_input.returnPressed.connect(action)
        panel_layout.addWidget(self.password_input)

        self.confirm_input = None
        if button_text.startswith("Create"):
            self.confirm_input = QLineEdit()
            self.confirm_input.setEchoMode(QLineEdit.EchoMode.Password)
            self.confirm_input.setPlaceholderText("Confirm master password")
            self.confirm_input.setMaxLength(1024)
            self.confirm_input.returnPressed.connect(action)
            panel_layout.addWidget(self.confirm_input)

        if error_message:
            error = QLabel(error_message)
            error.setStyleSheet("color: #ff9a9a;")
            error.setWordWrap(True)
            panel_layout.addWidget(error)

        unlock_button = QPushButton(button_text)
        unlock_button.setObjectName("primary")
        unlock_button.clicked.connect(action)
        panel_layout.addWidget(unlock_button)
        layout.addStretch(1)
        layout.addWidget(panel)
        layout.addStretch(1)

        footer = QLabel(
            "LOCAL ENCRYPTION  ·  NO CLOUD SYNC  ·  AUTO-LOCKS AFTER 5 MINUTES"
        )
        footer.setObjectName("muted")
        footer.setAlignment(Qt.AlignmentFlag.AlignCenter)
        layout.addWidget(footer)
        self.setCentralWidget(root)
        self.password_input.setFocus()

    def _create_vault(self):
        password = self.password_input.text()
        confirmation = self.confirm_input.text() if self.confirm_input else ""
        if len(password) < 12:
            self._show_locked("Use a master password with at least 12 characters.")
            return
        if password != confirmation:
            self._show_locked("The passwords do not match. Try again.")
            return
        try:
            self.vault = Vault.create(password, self.vault_path)
        except VaultError as exc:
            self._show_locked(str(exc))
            return
        finally:
            if self.password_input is not None:
                self.password_input.clear()
            if self.confirm_input is not None:
                self.confirm_input.clear()
        self._show_unlocked()

    def _unlock(self):
        password = self.password_input.text()
        try:
            self.vault = Vault.unlock(password, self.vault_path)
        except VaultError as exc:
            self._show_locked(str(exc))
            return
        finally:
            if self.password_input is not None:
                self.password_input.clear()
        self._show_unlocked()

    def _show_unlocked(self):
        self._last_activity = time.monotonic()
        root = QWidget()
        root.setObjectName("root")
        layout = QVBoxLayout(root)
        layout.setContentsMargins(34, 26, 34, 24)
        layout.setSpacing(16)

        header = QHBoxLayout()
        title_block = QVBoxLayout()
        eyebrow = QLabel("FLOWORK  /  PRIVATE UTILITIES")
        eyebrow.setObjectName("eyebrow")
        title = QLabel("Authenticator")
        title.setObjectName("title")
        subtitle = QLabel("Local codes. Encrypted at rest. No account sync.")
        subtitle.setObjectName("subtitle")
        title_block.addWidget(eyebrow)
        title_block.addWidget(title)
        title_block.addWidget(subtitle)
        header.addLayout(title_block, 1)

        add_button = QPushButton("+  Add account")
        add_button.setObjectName("primary")
        add_button.clicked.connect(self._add_account)
        header.addWidget(add_button)
        lock_button = QPushButton("Lock")
        lock_button.clicked.connect(self._show_locked)
        header.addWidget(lock_button)
        layout.addLayout(header)

        self.account_container = QWidget()
        self.account_layout = QVBoxLayout(self.account_container)
        self.account_layout.setContentsMargins(0, 0, 0, 0)
        self.account_layout.setSpacing(11)

        scroll = QScrollArea()
        scroll.setWidgetResizable(True)
        scroll.setWidget(self.account_container)
        layout.addWidget(scroll, 1)

        footer = QLabel(
            "Use passkeys where available. Keep recovery codes somewhere safe and offline."
        )
        footer.setObjectName("muted")
        layout.addWidget(footer)
        self.setCentralWidget(root)
        self._refresh_accounts()
        self._tick_timer.start(250)
        self.password_input = None
        self.confirm_input = None

    def _refresh_accounts(self):
        self._clear_account_cards()
        for account in self.vault.accounts():
            card = AccountCard(account, self._copy_code, self._remove_account)
            self.account_layout.addWidget(card)
            self.cards.append(card)
        self.account_layout.addStretch(1)
        if not self.cards:
            empty = QLabel(
                "No accounts yet. Add a setup key or otpauth URI to get started."
            )
            empty.setObjectName("muted")
            empty.setAlignment(Qt.AlignmentFlag.AlignCenter)
            empty.setMinimumHeight(140)
            self.account_layout.insertWidget(0, empty)

    def _clear_account_cards(self):
        self._tick_timer.stop()
        for card in self.cards:
            card.clear_code()
            card.deleteLater()
        self.cards = []
        if hasattr(self, "account_layout"):
            while self.account_layout.count():
                item = self.account_layout.takeAt(0)
                widget = item.widget()
                if widget is not None:
                    widget.deleteLater()

    def _tick(self):
        now = time.time()
        for card in self.cards:
            card.refresh(now)

    def _add_account(self):
        dialog = AddAccountDialog(self)
        if dialog.exec() != QDialog.DialogCode.Accepted:
            return
        try:
            self.vault.add_account(dialog.account_data())
        except VaultError as exc:
            QMessageBox.critical(self, "Could not save account", str(exc))
            return
        self._refresh_accounts()

    def _remove_account(self, account):
        answer = QMessageBox.question(
            self,
            "Remove account",
            f"Remove {account['issuer']} / {account['account']} from this vault?",
            QMessageBox.StandardButton.Remove | QMessageBox.StandardButton.Cancel,
            QMessageBox.StandardButton.Cancel,
        )
        if answer != QMessageBox.StandardButton.Remove:
            return
        try:
            self.vault.remove_account(account["id"])
        except VaultError as exc:
            QMessageBox.critical(self, "Could not remove account", str(exc))
            return
        self._refresh_accounts()

    def _copy_code(self, code):
        QApplication.clipboard().setText(code)
        self._clipboard_code = code
        self._clipboard_timer.start(CLIPBOARD_CLEAR_SECONDS * 1000)

    def _clear_clipboard(self):
        clipboard = QApplication.clipboard()
        if self._clipboard_code and clipboard.text() == self._clipboard_code:
            clipboard.clear()
        self._clipboard_code = None

    def _check_idle_lock(self):
        if self.vault and time.monotonic() - self._last_activity >= IDLE_LOCK_SECONDS:
            self._show_locked()

    def _lock_vault(self):
        self._tick_timer.stop()
        self._clear_clipboard()
        if self.vault is not None:
            self.vault.close()
            self.vault = None


def main(argv=None):
    parser = argparse.ArgumentParser(description="Flowork local authenticator")
    parser.add_argument(
        "--vault",
        type=Path,
        help=argparse.SUPPRESS,
    )
    args = parser.parse_args(argv)

    app = QApplication(sys.argv[:1])
    app.setApplicationName("Flowork Authenticator")
    app.setFont(QFont("Inter", 10))
    window = AuthenticatorWindow(args.vault)
    window.show()
    return app.exec()


if __name__ == "__main__":
    raise SystemExit(main())
