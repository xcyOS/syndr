PREFIX ?= /usr/local
BINDIR = $(PREFIX)/bin
DATADIR = $(PREFIX)/share
LIBDIR = $(PREFIX)/lib
# systemd user units are opt-in: xcyOS and Void run the session under runit
# (syndr-session, or xcyos-session syndr). `make install SYSTEMD=1` adds them.
SYSTEMD ?= 0

.PHONY: build install uninstall

TARGET_DIR = $(or $(CARGO_TARGET_DIR),target)

build:
	cargo build --release

install:
	install -Dm755 $(TARGET_DIR)/release/syndr $(DESTDIR)$(BINDIR)/syndr
	install -Dm755 resources/syndr-session $(DESTDIR)$(BINDIR)/syndr-session
	install -Dm644 resources/syndr.desktop $(DESTDIR)$(DATADIR)/wayland-sessions/syndr.desktop
	install -Dm644 resources/syndr-portals.conf $(DESTDIR)$(DATADIR)/xdg-desktop-portal/syndr-portals.conf
	if [ "$(SYSTEMD)" = 1 ]; then \
		install -Dm644 resources/syndr.service $(DESTDIR)$(LIBDIR)/systemd/user/syndr.service; \
		install -Dm644 resources/syndr-shutdown.target $(DESTDIR)$(LIBDIR)/systemd/user/syndr-shutdown.target; \
	fi
	install -Dm644 config.reference.toml $(DESTDIR)$(DATADIR)/syndr/config.reference.toml
	for f in extras/wallpapers/*.glsl extras/wallpapers/*/*.glsl; do \
		[ -e "$$f" ] || continue; \
		rel=$${f#extras/wallpapers/}; \
		install -Dm644 "$$f" "$(DESTDIR)$(DATADIR)/syndr/wallpapers/$$rel"; \
	done

uninstall:
	rm -f $(DESTDIR)$(BINDIR)/syndr
	rm -f $(DESTDIR)$(BINDIR)/syndr-session
	rm -f $(DESTDIR)$(DATADIR)/wayland-sessions/syndr.desktop
	rm -f $(DESTDIR)$(DATADIR)/xdg-desktop-portal/syndr-portals.conf
	rm -f $(DESTDIR)$(LIBDIR)/systemd/user/syndr.service
	rm -f $(DESTDIR)$(LIBDIR)/systemd/user/syndr-shutdown.target
	rm -rf $(DESTDIR)$(DATADIR)/syndr
