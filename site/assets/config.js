/* Trace — site configuration. Edit at deploy time.
 *
 * authEndpoint: base URL of the account API (the Go server in server/; see site/README.md).
 * Leave it null and the sign-up and sign-in pages run as a labelled preview: every screen works,
 * nothing is sent anywhere, and a badge says so.
 */
window.TRACE_AUTH = {
  authEndpoint: null,
};
