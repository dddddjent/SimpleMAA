# make install
prefix := $(HOME)/.local
icon := $(prefix)/share/icons/hicolor/256x256/apps/simplemaa.png

.PHONY: install
install:
	cargo build --release --locked
	install -Dm755 target/release/simplemaa "$(prefix)/bin/simplemaa"
	install -Dm644 assets/simplemaa.png "$(icon)"
	desktop-file-install --dir="$(prefix)/share/applications" \
		--set-key=Exec --set-value="$(prefix)/bin/simplemaa" \
		--set-key=Icon --set-value="$(icon)" assets/simplemaa.desktop
	gtk-update-icon-cache -f -t "$(prefix)/share/icons/hicolor"
	kbuildsycoca6
