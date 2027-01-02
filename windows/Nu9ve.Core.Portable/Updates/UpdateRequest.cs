using System.Net;

namespace Nu9ve.Updates;

/// <summary>The request every check makes (nu9ve-updates-v1 §3): the same for everyone, without following a redirection.</summary>
static class UpdateRequest
{
    static readonly TimeSpan whole = TimeSpan.FromSeconds(20);

    internal sealed record Reply(HttpStatusCode Status, Uri? Location, byte[] Body);

    internal static HttpRequestMessage Make(Uri address)
    {
        var request = new HttpRequestMessage(HttpMethod.Get, address);
        request.Headers.TryAddWithoutValidation("User-Agent", "nu9ve");
        request.Headers.TryAddWithoutValidation("Accept-Language", "*");
        request.Headers.TryAddWithoutValidation("Accept", "application/json");
        request.Headers.TryAddWithoutValidation("Accept-Encoding", "identity");
        return request;
    }

    /// <summary>Null: no answer, or one of more than <paramref name="limit"/> bytes. The body is read only with a 200.</summary>
    internal static async Task<Reply?> GetAsync(HttpClient client, Uri address, int limit)
    {
        if (address.Scheme != Uri.UriSchemeHttps) return null;
        using var time = new CancellationTokenSource(whole);
        using var request = Make(address);
        try
        {
            using var response = await client.SendAsync(request, HttpCompletionOption.ResponseHeadersRead, time.Token).ConfigureAwait(false);
            if (response.StatusCode != HttpStatusCode.OK) return new(response.StatusCode, response.Headers.Location, []);
            if (response.Content.Headers.ContentLength > limit) return null;
            await using var body = await response.Content.ReadAsStreamAsync(time.Token).ConfigureAwait(false);
            using var data = new MemoryStream();
            var part = new byte[16 * 1024];
            int read;
            while ((read = await body.ReadAsync(part, time.Token).ConfigureAwait(false)) > 0)
            {
                if (data.Length + read > limit) return null;
                data.Write(part, 0, read);
            }
            return new(HttpStatusCode.OK, null, data.ToArray());
        }
        catch (Exception error) when (error is HttpRequestException or OperationCanceledException or IOException) { return null; }
    }
}
