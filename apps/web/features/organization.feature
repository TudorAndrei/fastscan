Feature: Library organization
  The user files documents in folders and tags them, then filters the library.

  Background:
    Given the library has a document "Tax receipt" with one page
    And the library has a document "Lease" with one page

  Scenario: A folder shows only its documents
    When the user creates the folder "Taxes" in the library
    And the user puts the document "Tax receipt" in the folder "Taxes"
    Then the library filtered by the folder "Taxes" shows only "Tax receipt"

  Scenario: A tag shows only the documents that have it
    When the user tags the document "Lease" with "home"
    Then the library filtered by the tag "home" shows only "Lease"

  Scenario: Deleting a folder keeps its documents
    When the user creates the folder "Old" in the library
    And the user puts the document "Lease" in the folder "Old"
    And the user deletes the folder "Old"
    Then the library has 2 documents
