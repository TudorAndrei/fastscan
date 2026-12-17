Feature: Document classification and receipt details
  After text recognition, the app names the document type and, for a receipt,
  shows the receipt details. The user can change the type and edit the details.

  Background:
    Given the library has a document "Lunch" with one page

  Scenario: A page with receipt text makes the document a receipt
    Given the page of "Lunch" has the recognized text of a Romanian receipt
    When the user lets the app detect the type of "Lunch"
    Then the document type is "Receipt"
    And the receipt total is "4.50"
    And the library shows the type "Receipt" for "Lunch"

  Scenario: The user enters receipt details and exports them as CSV
    When the user marks the document "Lunch" as a receipt
    And the user enters the merchant "Corner Café" and the total "12,50"
    And the user saves the receipt details
    Then the exported CSV has the merchant "Corner Café" and the total "12.50"

  Scenario: A value that is not an amount is marked
    When the user marks the document "Lunch" as a receipt
    And the user enters the merchant "Corner Café" and the total "twelve"
    And the user saves the receipt details
    Then the total field is marked as not valid
