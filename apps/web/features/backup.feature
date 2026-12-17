Feature: Backups
  Browser storage is not permanent. The user saves all documents to one file
  and restores them from it.

  Scenario: A backup restores a deleted document
    Given the library has a document "Tax receipt" with one page
    When the user exports a backup in the settings
    And the user deletes the document "Tax receipt"
    And the user imports the backup in the settings
    Then the settings say that 1 document was restored
    And the library has the document "Tax receipt" with 1 page

  Scenario: An import skips a document that is already on the device
    Given the library has a document "Tax receipt" with one page
    When the user exports a backup in the settings
    And the user chooses to skip documents that are already on the device
    And the user imports the backup in the settings
    Then the settings say that 1 document was skipped
    And the library has 1 document

  Scenario: A damaged backup changes nothing
    Given the library has a document "Tax receipt" with one page
    When the user imports a damaged backup in the settings
    Then the settings say that the import failed and nothing was changed
    And the library has 1 document
