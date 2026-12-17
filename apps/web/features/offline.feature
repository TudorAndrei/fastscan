Feature: Offline use
  After the first visit, the app and the scanner engine work without a network.

  Scenario: The app and the scanner engine work offline
    Given the app is ready for offline use
    Then the offline cache holds the app shell, the manifest, the icons and both scanner engine builds
    When the device goes offline
    And the user opens the app again
    Then the document library is visible
    And the cached scanner engine compiles
    And the scanner engine starts without errors
