# Run on macOS with Xcode Command Line Tools and the iPhoneOS SDK.
ARCHS ?= arm64
IOS_MIN ?= 12.0
SDK ?= iphoneos
OUTPUT := build/AetherisPanel.dylib
SOURCES := AetherisPanel.m AEHTTP.m AEManagers.m

.PHONY: all clean
all: $(OUTPUT)

$(OUTPUT): $(SOURCES) AEHTTP.h AEManagers.h Makefile
	@command -v xcrun >/dev/null || { echo 'Apple xcrun + iPhoneOS SDK required (macOS/Xcode).'; exit 1; }
	mkdir -p build
	xcrun --sdk $(SDK) clang $(foreach arch,$(ARCHS),-arch $(arch)) \
		-isysroot "$$(xcrun --sdk $(SDK) --show-sdk-path)" \
		-miphoneos-version-min=$(IOS_MIN) -fobjc-arc -fblocks -dynamiclib \
		-Wall -Wextra -Wno-deprecated-declarations -O2 \
		-framework Foundation -framework UIKit -framework Security -framework CoreGraphics \
		-Wl,-install_name,@rpath/AetherisPanel.dylib -o $(OUTPUT) $(SOURCES)
	@echo 'Unsigned arm64 source build. Inject and sign with the same identity as the IPA.'

clean:
	rm -f $(OUTPUT)
