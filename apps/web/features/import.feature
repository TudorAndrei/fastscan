Feature: Photo import
  Photos from other apps and from the file manager become new documents.
  The app asks before it imports shared photos: any website can send a share.

  Scenario: A photo shared from another app becomes a new document
    Given the app is ready for offline use
    When another app shares a photo with the app
    Then the app asks to import 1 shared photo
    And the address has no share parameter
    When the user imports the shared photos
    Then the app opens a new document with the photo
    And the app deletes the shared photo from its cache

  Scenario: The user cancels a shared import
    Given the app is ready for offline use
    When another app shares a photo with the app
    And the app asks to import 1 shared photo
    And the user cancels the shared import
    Then the library has no documents
    And the app deletes the shared photo from its cache

  Scenario: A pending share stays after a reload
    Given the app is ready for offline use
    When another app shares a photo with the app
    And the app asks to import 1 shared photo
    And the user opens the app again
    Then the app asks to import 1 shared photo

  Scenario: A share from another website's page is rejected
    Given the app is ready for offline use
    When a page of another website sends a photo to the share target
    Then the document library is visible
    And the app has no shared photos in its cache
    And the app does not ask to import shared photos

  Scenario: A photo opened from the file manager becomes a new document
    When the installed app is opened with a photo from the file manager
    Then the app opens a new document with the photo
