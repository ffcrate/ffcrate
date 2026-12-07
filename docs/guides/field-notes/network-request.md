# Download a file and verify its contents

Start an HTTP download from a button and display the file after the host verifies its digest.

## Try the download {#try-the-request}

Choose `Fetch field brief`. On the first run, the preview fetches the text file from this site. Look for a request ending in `field-brief.txt` in the browser's Network tab. When the transfer and digest check finish, the text appears in the preview. On a later visit, the same browser profile can reuse the verified file.

## Send the request and wait for the reply {#send-a-command-from-a-press}

The button's `action` identifies the press in `Scene::update`. Mark the request as pending and push a `WindowCommand::System`. The host downloads the file asynchronously and returns an action with the result. While it runs, disable the button to prevent a duplicate request.

{{source src/lib.rs#network-view}}

## Read the verified result {#read-the-verified-result}

Enqueue the download with an ID, the expected SHA-256 digest and a byte limit. Ask the host to advance the transfer when it reports `Queued`. A `Complete` reply identifies the saved file. Read it as a browser blob and display the UTF-8 text after checking that you have all the bytes. If you replace the example file, change the digest and use a new transfer ID.

{{source src/lib.rs#download}}

## Handle failure {#handle-failure}

Clear the pending state and show the error if the connection drops, the server rejects the request or the digest differs. Network status can help explain a failure. The request's own reply tells you whether the file is ready. [Network API](/api/#ffcrate-network) · [Storage options](/libraries/storage-options/)
