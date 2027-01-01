using System.Net;

namespace Nu9ve.Updates;

/// <summary>
/// Where an app's list is. The request is the same for everyone (nu9ve-updates-v1 §3): nothing in it tells the installed
/// version, the account, the machine or the language, and a redirection is not followed.
/// </summary>
/// <param name="Address">Answers with the list of <paramref name="Product"/>. Only <c>https</c>: any other address always fails.</param>
public sealed record UpdateFeed(Uri Address, string Product, UpdateMachine Machine)
{
    static readonly TimeSpan answer = TimeSpan.FromSeconds(10), whole = TimeSpan.FromSeconds(20);

    public HttpRequestMessage Request()
    {
        var request = new HttpRequestMessage(HttpMethod.Get, Address);
        request.Headers.TryAddWithoutValidation("User-Agent", "nu9ve");
        request.Headers.TryAddWithoutValidation("Accept-Language", "*");
        request.Headers.TryAddWithoutValidation("Accept", "application/json");
        request.Headers.TryAddWithoutValidation("Accept-Encoding", "identity");
        return request;
    }

    /// <summary>Without cookies, credentials, cache or redirections.</summary>
    public static SocketsHttpHandler Handler() => new()
    {
        AllowAutoRedirect = false,
        UseCookies = false,
        Credentials = null,
        DefaultProxyCredentials = null,
        PreAuthenticate = false,
        AutomaticDecompression = DecompressionMethods.None,
        ActivityHeadersPropagator = null,
        ConnectTimeout = answer,
    };

    /// <summary>Null: it could not be asked or read.</summary>
    public Task<UpdateAnswer?> FetchAsync() => FetchAsync(Handler());

    /// <summary><paramref name="handler"/> is disposed at the end.</summary>
    public async Task<UpdateAnswer?> FetchAsync(HttpMessageHandler handler)
    {
        using var client = new HttpClient(handler) { Timeout = answer };
        if (Address.Scheme != Uri.UriSchemeHttps) return null;
        using var limit = new CancellationTokenSource(whole);
        using var request = Request();
        try
        {
            using var response = await client.SendAsync(request, HttpCompletionOption.ResponseHeadersRead, limit.Token).ConfigureAwait(false);
            if (response.StatusCode != HttpStatusCode.OK || response.Content.Headers.ContentLength > UpdateList.MaxBytes) return null;
            await using var body = await response.Content.ReadAsStreamAsync(limit.Token).ConfigureAwait(false);
            using var data = new MemoryStream();
            var part = new byte[16 * 1024];
            int read;
            while ((read = await body.ReadAsync(part, limit.Token).ConfigureAwait(false)) > 0)
            {
                if (data.Length + read > UpdateList.MaxBytes) return null;
                data.Write(part, 0, read);
            }
            return Read(data.ToArray());
        }
        catch (Exception error) when (error is HttpRequestException or OperationCanceledException or IOException) { return null; }
    }

    public UpdateAnswer? Read(ReadOnlyMemory<byte> data) => UpdateList.Read(data, Product, Machine);
}
