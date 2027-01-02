using System.Net;

namespace Nu9ve.Updates;

/// <summary>
/// Where an app's list is. The request is the same for everyone (nu9ve-updates-v1 §3): nothing in it tells the installed
/// version, the account, the machine or the language, and a redirection is not followed.
/// </summary>
/// <param name="Address">Answers with the list of <paramref name="Product"/>. Only <c>https</c>: any other address always fails.</param>
public sealed record UpdateFeed(Uri Address, string Product, UpdateMachine Machine)
{
    internal static readonly TimeSpan Patience = TimeSpan.FromSeconds(10);

    public HttpRequestMessage Request() => UpdateRequest.Make(Address);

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
        ConnectTimeout = Patience,
    };

    /// <summary>Null: it could not be asked or read.</summary>
    public Task<UpdateAnswer?> FetchAsync() => FetchAsync(Handler());

    /// <summary><paramref name="handler"/> is disposed at the end.</summary>
    public async Task<UpdateAnswer?> FetchAsync(HttpMessageHandler handler)
    {
        using var client = new HttpClient(handler) { Timeout = Patience };
        var reply = await UpdateRequest.GetAsync(client, Address, UpdateList.MaxBytes).ConfigureAwait(false);
        return reply is { Status: HttpStatusCode.OK } ? Read(reply.Body) : null;
    }

    public UpdateAnswer? Read(ReadOnlyMemory<byte> data) => UpdateList.Read(data, Product, Machine);
}
