<%@ Page Language="C#" AutoEventWireup="true" CodeBehind="Lista.aspx.cs" Inherits="Sitio.Lista" %>
<table class="lista">
    <thead>
        <tr><th>Nombre</th></tr>
    </thead>
    <tbody>
        <asp:Repeater ID="Personas" runat="server">
            <ItemTemplate>
                <tr><td><%# Eval("Nombre") %></td></tr>
            </ItemTemplate>
        </asp:Repeater>
    </tbody>
</table>
