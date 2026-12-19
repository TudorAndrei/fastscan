Feature: Local page flattening

  Scenario: A model file fails verification
    Given a document with one imported page
    When the user edits page 1
    And the user selects an invalid UVDoc file
    Then the editor reports a UVDoc file error
    When the user saves the page
    Then the app opens a new document with the photo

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
