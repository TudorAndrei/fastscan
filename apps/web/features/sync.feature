Feature: Sync
  The user keeps documents in step across devices through storage that they
  set up in the app: a WebDAV folder (for example Nextcloud), or their own
  Google Drive or Dropbox app. The deployment registers no OAuth app.
  Documents leave a device only to the storage that the user connected.

  Scenario: Every sync provider is offered
    When the user opens the sync settings
    Then the user can choose WebDAV, Google Drive and Dropbox

  Scenario: A document scanned on one device appears on another
    Given a WebDAV server for sync
    And the library has a document "Tax receipt" with one page
    When the user connects the WebDAV server in the settings
    Then the WebDAV server has the document "Tax receipt"
    When the user connects the same WebDAV server on a second device
    Then the second device has the document "Tax receipt" with 1 page

  Scenario: A change on both devices keeps both versions
    Given a WebDAV server for sync
    And the library has a document "Lease" with one page
    And the user connects the WebDAV server in the settings
    And the user connects the same WebDAV server on a second device
    When the user renames the document "Lease" to "Lease 2026" and syncs
    And the user renames the document "Lease" to "Lease (draft)" on the second device and syncs
    Then the second device lists a conflict for "Lease (draft)"
    And the second device has the documents "Lease (draft) (conflict copy)" and "Lease 2026"

  Scenario Outline: The user sets up their own <provider> app
    When the user opens the sync settings
    And the user chooses <provider>
    Then the settings show the redirect URI of the app
    When the user enters the <field> "<client id>" and connects
    Then the browser goes to the <provider> sign-in page for the client "<client id>"
    And the sign-in uses PKCE with the redirect URI of the app
    When the user refuses access on the sign-in page
    Then the settings say that access was refused
    And the settings keep the <field> "<client id>"

    Examples:
      | provider     | field           | client id                                                          |
      | Google Drive | OAuth client ID | 123456789012-abcdefghijklmnopqrstuvwxyz012345.apps.googleusercontent.com |
      | Dropbox      | App key         | abc123def456ghi                                                    |

  Scenario: A client id that is not valid is refused
    When the user opens the sync settings
    And the user chooses Google Drive
    And the user enters the OAuth client ID "GOCSPX-not-a-client-id" and connects
    Then the settings say that the client ID is not valid
