Feature: Storage recovery
  The browser can delete the storage of a site that is not persistent. The app finds data that
  the browser deleted, tells the user, and suggests a backup restore.

  Scenario: The app tells the user that the browser deleted the files of a document
    Given the library has a document "Tax receipt" with one page
    When the browser deletes the stored files of the app
    And the user opens the app again
    Then the app says that the browser deleted files of 1 document
    When the user selects "Open settings" in the message
    Then the settings say that stored files are missing and suggest a backup restore

  Scenario: The app keeps the files when the browser deleted the list of documents
    Given the library has a document "Tax receipt" with one page
    When the browser deletes the document list of the app
    And the user opens the app again
    Then the app says that the browser deleted the list of documents
    And the stored files of the app are still there
