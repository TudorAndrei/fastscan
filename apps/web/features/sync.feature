Feature: Sync
  The user keeps documents in step across devices through a WebDAV server,
  for example Nextcloud. Documents leave a device only to the server that the
  user connected.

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
