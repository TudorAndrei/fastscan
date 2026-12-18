Feature: Scanner engine build
  The app detects what the browser supports and loads the matching scanner build.
  GitHub Pages cannot send the COOP and COEP headers, so the service worker adds them.

  Scenario: A cross-origin isolated browser runs the threaded build
    When the user opens the settings
    Then the page is cross-origin isolated
    And the app loaded at most twice
    And the settings show the threaded engine build with its thread count

  Scenario: A browser without cross-origin isolation runs the SIMD build
    Given the browser cannot start the service worker
    When the user opens the settings without cross-origin isolation
    Then the settings show the SIMD engine build
