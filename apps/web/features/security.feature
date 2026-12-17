Feature: Content Security Policy
  The production page runs only its own scripts and WebAssembly.
  Every scenario in every feature also fails when the policy blocks something
  that the app needs.

  Scenario: The page enforces a strict policy
    When the user opens the app
    Then the page policy allows only same-origin scripts and WebAssembly
    And the page policy blocks plugins and base URL changes
    And the page does not run an injected inline script

  Scenario: The page connects only to its own origin and the sync servers of the build
    When the user opens the app
    Then the page policy allows connections only to the app and the WebDAV server of the build
