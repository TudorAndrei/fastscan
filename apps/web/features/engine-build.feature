Feature: Scanner engine build
  The app detects what the browser supports and loads the matching scanner build.

  Scenario: A browser with WebAssembly SIMD runs the SIMD build
    When the user opens the settings
    Then the settings show the SIMD engine build
