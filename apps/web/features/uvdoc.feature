Feature: Local page flattening

  Scenario: Settings can recover from an incomplete download
    Given the first UVDoc download has an invalid size
    When the user requests UVDoc in Settings
    Then Settings offers a new UVDoc download

  Scenario: A model file fails verification
    Given a document with one imported page
    When the user edits page 1
    And the server sends an invalid UVDoc model during flattening
    Then the editor reports a UVDoc file error
    When the user saves the page
    Then the app opens a new document with the photo

  Scenario: A download in Settings prepares the first correction for offline use
    Given a document with the local UVDoc test photo
    When the user downloads UVDoc in Settings and reopens the document
    And the device goes offline
    And the user edits page 1
    And the user flattens the full photo with UVDoc
    Then the page is shown side by side before and after the adjustments

  Scenario: A saved correction belongs to one crop
    Given a document with the local UVDoc test photo
    When the user edits page 1
    And the user flattens the full photo with UVDoc
    Then the page is shown side by side before and after the adjustments
    When the user saves the page
    And the user edits page 1
    Then the saved UVDoc correction is active
    When the user moves the top left corner of the corrected page
    Then the editor requests a new UVDoc correction
    When the device goes offline
    And the user stops a UVDoc correction
    And the user applies UVDoc again
    And the user saves the page
    And the user removes the UVDoc model and reopens the document
    And the user edits page 1
    Then the saved UVDoc correction is active
    When the user opens the adjustments
    Then the page is shown side by side before and after the adjustments
