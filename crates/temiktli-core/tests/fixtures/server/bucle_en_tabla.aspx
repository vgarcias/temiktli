<%@ Page Language="C#" AutoEventWireup="true" CodeBehind="Noticias.aspx.cs" Inherits="Sitio.Noticias" %>
<table>
    <tr><th>Titular</th><th>Fecha</th></tr>
    <% foreach (var n in Noticias) { %>
    <tr>
        <td><%: n.Titular %></td>
        <td><%: n.Fecha.ToShortDateString() %></td>
    </tr>
    <% } %>
</table>
