# Builds hbl.nsp. The tools come from switch-tools-oxide or from switch-tools.

ELF := target/aarch64-nintendo-switch-freestanding/release/hbl

.PHONY: all clean FORCE

all: hbl.nsp

hbl.nsp: exefs/main exefs/main.npdm
	build_pfs0 exefs $@

exefs/main: $(ELF) | exefs
	elf2nso $< $@

exefs/main.npdm: hbl.json | exefs
	npdmtool $< $@

exefs:
	mkdir -p $@

# Cargo knows better what is out of date.
$(ELF): FORCE
	cargo build-switch --release --package hbl

clean:
	cargo clean
	rm -rf exefs hbl.nsp
