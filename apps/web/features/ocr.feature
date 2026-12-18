Feature: Recognized text
  The app recognizes the text of each page on the device. The user reads and copies it in the
  page viewer, finds documents by it in the library, and gets it as a searchable PDF layer.
  The tests cannot download the real models, so a stand-in OCR worker returns a fixed result.

  Scenario: The page viewer shows the recognized text with its language and confidence
    Given text recognition reads "Facultatea de Științe Exacte" on every page
    And the library has a document "Diploma" with one page
    When the user opens the text of page 1 of "Diploma"
    Then the viewer shows the recognized text "Facultatea de Științe Exacte"
    And the viewer shows the language "Romanian" and the confidence "90%"
    And focusing the first text line highlights its words on the page
    And the user can copy the recognized text

  Scenario: Search finds recognized text without regard to case or diacritics
    Given the library has a document "Lease" with one page
    And text recognition reads "Facultatea de Științe Exacte" on every page
    And the library has a document "Diploma" with one page
    And the text of "Diploma" is recognized
    When the user searches the library for "STIINTE"
    Then the search results show only "Diploma" with page 1 and the match "Științe"
    When the user opens the page 1 search result
    Then the viewer shows the recognized text "Facultatea de Științe Exacte"

  Scenario: The exported PDF has the recognized text as an invisible layer
    Given text recognition reads "Facultatea de Științe Exacte" on every page
    And the browser cannot share files
    And the library has a document "Diploma" with one page
    And the text of "Diploma" is recognized
    When the user exports the document as a PDF
    Then the PDF has the invisible text "Facultatea de Științe Exacte"

  Scenario: A failed recognition can be tried again
    Given text recognition fails once, then reads "Contract de închiriere"
    And the library has a document "Lease" with one page
    When the user opens the text of page 1 of "Lease"
    Then the viewer says that text recognition failed
    When the user tries the recognition again
    Then the viewer shows the recognized text "Contract de închiriere"

  Scenario: Without the models the viewer sends the user to Settings
    Given the library has a document "Lease" with one page
    When the user opens the text of page 1 of "Lease"
    Then the viewer says that the text recognition models are needed
    When the user follows the link to Settings
    Then the settings show the text recognition models
