# ASUS TUF Touchpad I2C & AMD GPIO Resolution

## 1. Context & Activation Scope
Triggered when diagnosing, repairing, or configuring touchpads on ASUS laptops (notably ASUS TUF Gaming FA506/FA507/FA706 series), I2C HID devices, missing touchpad interrupts, or deferred probes (`touchpad`, `asuf1203`, `elan1203`, `i2c_hid`, `pinctrl_amd`, `amdi0030`, `ite5570`).

## 2. Mandatory Behavioral Invariants
- **Hardware Architecture Awareness:** Modern ASUS TUF laptops (Ryzen-based) route touchpads exclusively through I2C (`ASUF1203` or `ELAN1203`) via the AMD Promontory GPIO controller (`AMDI0030:00`), NOT through the legacy PS/2 AUX bus (`i8042`).
- **Driver Prerequisite Check:** The touchpad requires kernel driver `CONFIG_PINCTRL_AMD=y` to allocate the GPIO interrupt pin. Without this driver, `i2c_hid_acpi` fails with deferred probe (`waiting_for_supplier`), rendering PS/2 kernel parameters (`i8042.nopnp`) completely ineffective.
- **Bootloader & DKMS Integration:** When switching to a kernel containing `CONFIG_PINCTRL_AMD` (such as the generic Ubuntu LTS kernel), ensure NVIDIA DKMS modules (`nvidia-dkms-*-open`) are built and installed, and configure `/etc/default/grub` to set the new kernel entry as default via `update-grub`.

## 3. Strict Prohibitions
- NEVER assume laptop touchpads on modern AMD platforms use PS/2 emulation without inspecting DSDT tables or sysfs device trees.
- NEVER reboot without verifying that DKMS graphic drivers and bootloader default menu entries are updated.
