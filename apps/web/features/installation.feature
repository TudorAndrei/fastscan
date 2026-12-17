Feature: Installation
  The production build is a PWA that the browser can install.

  Scenario: The browser reads the manifest without errors
    When the user opens the app
    Then the browser reads the manifest without errors
    And the manifest has a fixed app id
    And the manifest accepts photos that other apps share

  Scenario: The browser can install the app
    Given the app is ready for offline use
    Then the browser reports no installability errors
