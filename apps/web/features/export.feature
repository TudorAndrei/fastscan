Feature: Page export
  The user exports one page as a PNG image. The app makes the PNG again from the original photo
  with the stored settings, so the image has no JPEG loss.

  Scenario: A page is shared as PNG where the browser can share files
    Given the browser can share files
    And a document with one imported page
    When the user exports page 1 as PNG
    Then the app shares a PNG image named after the document and page 1

  Scenario: A page is downloaded as PNG where the browser cannot share files
    Given the browser cannot share files
    And a document with one imported page
    When the user exports page 1 as PNG
    Then the app downloads a PNG image named after the document and page 1
