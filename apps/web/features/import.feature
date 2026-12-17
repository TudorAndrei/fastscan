Feature: Photo import
  Photos from other apps and from the file manager become new documents.

  Scenario: A photo shared from another app becomes a new document
    Given the app is ready for offline use
    When another app shares a photo with the app
    Then the app opens a new document with the photo
    And the address has no share parameter
    And the app deletes the shared photo from its cache

  Scenario: A photo opened from the file manager becomes a new document
    When the installed app is opened with a photo from the file manager
    Then the app opens a new document with the photo
