CXX ?= c++
ARCHS ?= arm64
IOS_MIN ?= 16.0
COMMON := -std=c++17 -Wall -Wextra -Werror
CORE := AssistCore.cpp AssistCore.hpp

.PHONY: all test sanitize ios clean
all: test
build:
	mkdir -p build
build/core-tests: $(CORE) tests/core_tests.cpp | build
	$(CXX) $(COMMON) -O2 AssistCore.cpp tests/core_tests.cpp -o $@
test: build/core-tests
	./build/core-tests
sanitize: | build
	$(CXX) $(COMMON) -O1 -g -fsanitize=address,undefined -fno-omit-frame-pointer AssistCore.cpp tests/core_tests.cpp -o build/core-tests-sanitize
	./build/core-tests-sanitize
ios: | build
	@command -v xcrun >/dev/null || { echo 'Required: macOS + Xcode + iPhoneOS SDK. No iOS binary was generated.'; exit 1; }
	xcrun --sdk iphoneos clang++ $(COMMON) $(foreach arch,$(ARCHS),-arch $(arch)) \
	  -isysroot "$$(xcrun --sdk iphoneos --show-sdk-path)" \
	  -miphoneos-version-min=$(IOS_MIN) -fvisibility=hidden -O2 -c AssistCore.cpp -o build/AssistCore-ios.o
	xcrun --sdk iphoneos clang++ $(COMMON) $(foreach arch,$(ARCHS),-arch $(arch)) \
	  -isysroot "$$(xcrun --sdk iphoneos --show-sdk-path)" \
	  -miphoneos-version-min=$(IOS_MIN) -fobjc-arc -fblocks -fvisibility=hidden -dynamiclib -O2 \
	  -framework UIKit -framework Foundation -framework ReplayKit -framework CoreImage \
	  -framework CoreMedia -framework CoreVideo -framework CoreGraphics -framework ImageIO -framework QuartzCore \
	  -Wl,-install_name,@rpath/StrikerAssist.dylib \
	  StrikerAssist.mm build/AssistCore-ios.o -o build/StrikerAssist.dylib
	shasum -a 256 build/StrikerAssist.dylib > build/SHA256SUMS
clean:
	rm -f build/core-tests build/core-tests-sanitize build/AssistCore-ios.o build/StrikerAssist.dylib build/SHA256SUMS
